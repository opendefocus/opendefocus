//! Hardware tests: the summary shader agrees with the host summary of the same layers.
use super::*;
use crate::runners::Turn;
use ndarray::Array2;

/// Largest disc radius of the scene.
const MAX_RADIUS: f32 = 12.0;

/// Returns the colour and CoC of a `width` by `height` scene with focus bands too narrow to resolve along both axes and
/// one wide enough, soft and hard silhouettes, and near discs at the largest radius.
fn scene(width: usize, height: usize) -> (Array3<f32>, Array2<f32>) {
    let coc = Array2::from_shape_fn((height, width), |(y, x)| {
        let (x, y) = (x as f32, y as f32);
        match (x < 24.0, y < 20.0) {
            (true, true) => (x - 11.0) * 2.0,
            (true, false) => (y - 31.0) * -2.5,
            (false, true) => (x - 34.0) * 0.4,
            (false, false) if (x - 40.0).hypot(y - 32.0) < 7.0 => MAX_RADIUS,
            (false, false) => -6.0,
        }
        .clamp(-MAX_RADIUS, MAX_RADIUS)
    });
    let color = Array3::from_shape_fn((height, width, 4), |(y, x, channel)| {
        let edge = (7.5 - (x as f32 - 40.0).hypot(y as f32 - 32.0)).clamp(0.0, 1.0);
        let detail = 0.02 * ((x * 7 + y * 3) % 5) as f32;
        [0.1 + 0.8 * edge + detail, 0.3, 0.9 - 0.7 * edge, 1.0][channel]
    });
    (color, coc)
}

/// Returns the floats of `buffer`.
async fn read_floats(runner: &WgpuRunner, buffer: &WorkingBuffer) -> Vec<f32> {
    let staging = runner.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Summary test readback"),
        size: buffer.size(),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = runner.recorder("Summary test encoder");
    encoder.copy_buffer_to_buffer(buffer.raw(), 0, &staging, 0, buffer.size());
    let (sender, receiver) = futures_channel::oneshot::channel();
    encoder.map_buffer_on_submit(&staging, wgpu::MapMode::Read, .., move |result| {
        crate::runners::wgpu::complete_readback(sender, result);
    });
    encoder.submit();
    runner.wait_for_gpu().unwrap();
    receiver.await.unwrap().unwrap();
    let view = staging.slice(..).get_mapped_range().unwrap();
    bytemuck::cast_slice(&view).to_vec()
}

#[tokio::test]
#[ignore = "requires an available hardware GPU"]
/// Tiles, focus crossings and silhouette distances equal those of the host, for frames that start inside a tile and
/// whose width does not fill the last word of crossings.
async fn hardware_the_summary_equals_that_of_the_host() {
    let runner = WgpuRunner::new_adaptive().await.expect("hardware GPU");
    for ((width, height), origin) in [
        ((64, 48), [0, 0]),
        ((59, 45), [-5, 23]),
        ((61, 47), [7, -16]),
    ] {
        let (color, coc) = scene(width, height);
        let (_, layers) = runner
            .classify_prepare_and_summarize(&color, &coc, origin, MAX_RADIUS, true, &Turn::Alone)
            .await
            .unwrap();
        let host = layers.host.as_deref().unwrap();
        let expected = LayerSummary::of(host, tile_origin(origin), MAX_RADIUS);
        assert!(expected.is_valid());
        assert_eq!(layers.summary, expected, "{width}x{height} at {origin:?}");
        let axes = expected.crossings.iter().fold(0, |all, word| all | word);
        let axes = (0..PIXELS_PER_WORD).fold(0, |all, pixel| all | (axes >> (pixel * 4)) & 0xf);
        assert_eq!(axes & 3, 3, "the scene has crossings along both axes");
        assert!(expected.tiles.iter().any(|tile| tile.capped > 0));
        assert!(expected.tiles.iter().any(|tile| tile.far_coc < 0.0));
        assert!(
            host.near_edge_distance
                .iter()
                .any(|distance| *distance > 0.0)
        );
        assert_eq!(
            read_floats(&runner, &layers.edge_distances).await,
            host.near_edge_distance
        );
    }
}
