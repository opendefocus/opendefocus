//! Builds the near and far integral trees of the Accurate gather on the GPU, from the prepared layers that the gather
//! textures are packed from, so the trees are neither built on the host nor uploaded.
use super::{Error, Result, WgpuRunner, dispatch_pass};

/// Floats per pixel of the uploaded prepared layers: one [`crate::runners::adaptive::AdaptiveLayerPixel`].
const LAYER_STRIDE: u32 = 12;
/// Threads per workgroup of `build_tree_level`.
const WORKGROUP_SIZE: u32 = 64;
/// Largest workgroup count along one dispatch axis.
const MAX_WORKGROUPS: u32 = 65_535;
/// Words per tree node, and per record of deviations.
const NODE_WORDS: u64 = 8;
/// Bytes of the summed squared colour of a node, near and far each.
const SQUARE_BYTES: u64 = 16;

/// Uniform parameters of one level of the tree build; mirrors `TreeParams` in `adaptive_integral_tree.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(super) struct TreeParams {
    /// Frame width in pixels.
    width: u32,
    /// Nodes in each tree.
    count: u32,
    /// Half the side of the blocks this level sums.
    half_size: u32,
    /// Floats per pixel of the prepared layers.
    stride: u32,
    /// Nonzero when the deviation records follow the nodes.
    deviations: u32,
    /// Nodes per row of the two-dimensional dispatch.
    row: u32,
    /// Pads the struct to the 16-byte uniform alignment.
    _padding: [u32; 2],
}

/// Bytes of a tree of `count` nodes, with the deviation records when `deviations`.
fn tree_bytes(count: u64, deviations: bool) -> u64 {
    let records = if deviations {
        count + count.div_ceil(NODE_WORDS)
    } else {
        count
    };
    records * NODE_WORDS * 4
}

impl WgpuRunner {
    /// Builds the near and far trees of the `size` frame whose prepared pixels `layers` holds, `stride` floats each,
    /// on the queue, and returns their node buffers. `topology` is the buffer of [`Self::integral_topology`]. With
    /// `deviations` the deviation of every node follows the nodes. A frame of one pixel has no node: its buffers hold
    /// zeros.
    ///
    /// # Errors
    /// Returns `AdaptiveClassifierUnavailable` without the tree pipeline, and `SizeLimitExceeded` when a tree does not
    /// fit `max_storage` bytes.
    pub(super) fn build_gpu_integral_trees(
        &self,
        layers: &wgpu::Buffer,
        topology: &wgpu::Buffer,
        (width, height): (u32, u32),
        deviations: bool,
        max_storage: u64,
    ) -> Result<[wgpu::Buffer; 2]> {
        let pipeline = self
            .adaptive_integral_tree
            .as_ref()
            .ok_or(Error::AdaptiveClassifierUnavailable)?;
        let count = crate::kernel::integral_node_count(width, height);
        let count = u32::try_from(count).map_err(|_| Error::SizeLimitExceeded)?;
        // The empty topology still names one node, and the gather may read its deviation record: zeros.
        let bytes = tree_bytes(u64::from(count.max(1)), deviations || count == 0);
        let squares = u64::from(count) * 2 * SQUARE_BYTES;
        if bytes > max_storage || squares > max_storage {
            return Err(Error::SizeLimitExceeded);
        }
        let tree = |label| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: bytes,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
        };
        let trees = [
            tree("Adaptive near integral hierarchy"),
            tree("Adaptive far integral hierarchy"),
        ];
        if count == 0 {
            return Ok(trees);
        }
        let squares = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Adaptive integral tree squared colour"),
            size: squares,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let row = count.min(MAX_WORKGROUPS * WORKGROUP_SIZE);
        let workgroups = [row.div_ceil(WORKGROUP_SIZE), count.div_ceil(row)];
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Adaptive integral tree encoder"),
            });
        let mut half_size = 1;
        while half_size < crate::kernel::integral_root_size(width, height) {
            let params = self.uniform_buffer(
                "Adaptive integral tree level",
                bytemuck::bytes_of(&TreeParams {
                    width,
                    count,
                    half_size,
                    stride: LAYER_STRIDE,
                    deviations: u32::from(deviations),
                    row,
                    _padding: [0; 2],
                }),
            );
            let bind_group = self.buffer_bind_group(
                "Adaptive integral tree level",
                pipeline,
                &[
                    (0, &params),
                    (1, layers),
                    (2, topology),
                    (3, &trees[0]),
                    (4, &trees[1]),
                    (5, &squares),
                ],
            );
            // Each level reads the nodes the one before wrote, so every level is its own pass.
            dispatch_pass(
                &mut encoder,
                "Adaptive integral tree level",
                pipeline,
                &bind_group,
                workgroups,
            );
            half_size *= 2;
        }
        self.queue.submit([encoder.finish()]);
        Ok(trees)
    }
}

#[cfg(test)]
/// Hardware tests of the GPU tree build against the host build.
mod tests {
    use super::*;
    use crate::runners::adaptive::{
        AdaptiveLayerPixel, PreparedLayers, build_gather_integral_nodes_with_deviations,
    };

    /// Prepared layers of a `width` by `height` frame with every case the trees treat apart: invalid and partly valid
    /// pixels, CoC at and below the summed minimum, the near fade-in and far CoC of both signs.
    fn layers(width: usize, height: usize) -> PreparedLayers {
        let pixels = (0..width * height)
            .map(|index| {
                let wave = |period: usize, scale: f32| (index % period) as f32 * scale;
                let valid = [0.0, 0.3, 1.0, 1.0][index % 4];
                AdaptiveLayerPixel {
                    near_rgba: [wave(7, 0.5), wave(11, 0.2), 3.0, valid].map(|value| value * valid),
                    far_rgba: [wave(5, 0.7), 1.0, wave(13, 40.0), 1.0],
                    near_coc: wave(17, 0.4) - 1.0,
                    far_coc: wave(19, 2.0) - 30.0,
                    near_valid: valid,
                    far_valid: [1.0, 0.0, 0.6][index % 3],
                }
            })
            .collect();
        PreparedLayers {
            width,
            height,
            pixels,
            near_edge_distance: vec![-1.0; width * height],
        }
    }

    /// Reads `buffer` back as words.
    async fn read_words(runner: &WgpuRunner, buffer: &wgpu::Buffer) -> Vec<u32> {
        let staging = runner.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: buffer.size(),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = runner
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_buffer_to_buffer(buffer, 0, &staging, 0, buffer.size());
        runner.queue.submit([encoder.finish()]);
        let (sender, receiver) = futures_channel::oneshot::channel();
        staging
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                sender.send(result).ok();
            });
        runner.wait_for_gpu().unwrap();
        receiver.await.unwrap().unwrap();
        bytemuck::cast_slice(&staging.slice(..).get_mapped_range().unwrap()).to_vec()
    }

    #[tokio::test]
    #[ignore = "requires an available hardware GPU"]
    /// The GPU trees, deviations included, hold the sums of the host build, up to the rounding of another order of
    /// additions.
    async fn hardware_gpu_trees_match_the_host_build() {
        let runner = WgpuRunner::new_adaptive().await.unwrap();
        let max_storage = runner.device.limits().max_storage_buffer_binding_size;
        for (width, height) in [(1, 1), (2, 1), (37, 23), (130, 67)] {
            let prepared = layers(width, height);
            let (near, far) = build_gather_integral_nodes_with_deviations(&prepared).unwrap();
            let size = (width as u32, height as u32);
            let layers = runner.upload_prepared_layers(&prepared, None).unwrap();
            let topology = runner
                .integral_topology(size.0, size.1, true, max_storage)
                .unwrap();
            let trees = runner
                .build_gpu_integral_trees(&layers, &topology, size, true, max_storage)
                .unwrap();
            for (expected, tree) in [near, far].iter().zip(&trees) {
                let actual = read_words(&runner, tree).await;
                let expected: &[u32] = bytemuck::cast_slice(expected);
                assert_eq!(actual.len(), expected.len(), "{width}x{height}");
                for (index, (actual, expected)) in actual.iter().zip(expected).enumerate() {
                    let [actual, expected] = [actual, expected].map(|word| f32::from_bits(*word));
                    assert!(
                        (actual - expected).abs() <= 1e-5 * expected.abs().max(1e-3),
                        "{width}x{height} word {index}: {actual} != {expected}"
                    );
                }
            }
        }
    }
}
