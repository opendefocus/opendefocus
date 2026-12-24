//! Draws the scene on the GPU, sharp: linear light and the distance of every pixel. OpenDefocus makes the photograph.
use crate::{
    lens::blur_per_diopter,
    motion::{camera, lightning, logo_shown, strike},
    props::{Card, Light, WIZARD, cards, lights},
};
use anyhow::{Context, Result, bail};
use ndarray::{Array2, Array3};
use wgpu::util::DeviceExt;

/// Side in pixels of the tiles that the scene is drawn in, each short enough for the operating system.
const TILE: usize = 320;
/// Number of times that tiles which the GPU gave up on are drawn again.
const ATTEMPTS: usize = 10;
/// The shader, in parts that each hold one kind of thing.
const SHADER: &str = concat!(
    include_str!("shaders/common.wgsl"),
    include_str!("shaders/pier.wgsl"),
    include_str!("shaders/sky.wgsl"),
    include_str!("shaders/materials.wgsl"),
    include_str!("shaders/village.wgsl"),
    include_str!("shaders/flat.wgsl"),
    include_str!("shaders/weather.wgsl"),
    include_str!("shaders/main.wgsl"),
);

/// What a pass draws.
#[derive(Clone, Copy)]
pub enum Pass {
    /// Everything but the falling rain.
    Scene = 1,
    /// The rain between the logo and the wizard.
    RainBefore = 2,
    /// The rain before the logo.
    RainNear = 3,
    /// The rain behind the wizard.
    RainBehind = 4,
}

/// Everything the shader needs to know to draw one moment.
pub struct Moment {
    /// Width and height in pixels.
    pub size: [usize; 2],
    /// The numbers of `P` in the shader, without the tile and the pass.
    numbers: [f32; 16],
    /// The lamps.
    lights: Vec<Light>,
    /// The flat things.
    cards: Vec<Card>,
}

impl Moment {
    /// The scene at `t` seconds for a picture of `size` pixels.
    pub fn new(size: [usize; 2], t: f32) -> Self {
        let width = size[0] as f32;
        let camera = camera(t);
        let (cards, far) = cards(t);
        let mut lights = lights(t);
        for light in &mut lights[0][4..7] {
            *light *= 1.0 - 0.6 * logo_shown(t);
        }
        let [x, y, z] = camera.place;
        let [look_x, look_y, look_z] = camera.target;
        Self {
            size,
            numbers: [
                width,
                size[1] as f32,
                0.86 * width,
                blur_per_diopter(width),
                x,
                y,
                z,
                lightning(t) + 0.09 * strike(t),
                look_x,
                look_y,
                look_z,
                camera.focus,
                t,
                WIZARD[0],
                WIZARD[1],
                far as f32,
            ],
            lights,
            cards,
        }
    }
}

/// The GPU and the program that draws the scene.
pub struct Scene {
    /// The GPU.
    device: wgpu::Device,
    /// Its queue of work.
    queue: wgpu::Queue,
    /// The compiled shader.
    pipeline: wgpu::ComputePipeline,
}

/// The buffers of one drawing.
struct Buffers {
    /// Lamps, flat things, colour and distance: bindings 1 to 4 of the shader.
    bound: [wgpu::Buffer; 4],
    /// Colour and distance where the CPU can read them.
    read: wgpu::Buffer,
}

impl Scene {
    /// Compiles the scene for the GPU of this computer.
    ///
    /// # Errors
    /// Returns an error when there is no usable GPU.
    pub async fn new() -> Result<Self> {
        let instance = wgpu::Instance::default();
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions::default())
            .await?;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await?;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("header scene"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("header scene"),
            layout: None,
            module: &module,
            entry_point: Some("main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        Ok(Self {
            device,
            queue,
            pipeline,
        })
    }

    /// Draws one pass of `moment`: RGBA in linear light, and the distance in metres.
    ///
    /// # Errors
    /// Returns an error when the GPU fails, or keeps giving up on a part of the picture.
    pub fn draw(&self, moment: &Moment, pass: Pass) -> Result<(Array3<f32>, Array2<f32>)> {
        let [width, height] = moment.size;
        let buffers = self.buffers(moment);
        let mut left: Vec<[usize; 2]> = (0..height)
            .step_by(TILE)
            .flat_map(|y| (0..width).step_by(TILE).map(move |x| [x, y]))
            .collect();
        for _ in 0..ATTEMPTS {
            for &tile in &left {
                self.draw_tile(moment, pass, tile, &buffers);
            }
            let values = self.read(&buffers, width * height)?;
            // A tile that the operating system stopped has no alpha.
            left.retain(|&[x, y]| {
                (y..(y + TILE).min(height)).any(|row| {
                    (x..(x + TILE).min(width))
                        .any(|column| values[(row * width + column) * 4 + 3] < 1.0)
                })
            });
            if left.is_empty() {
                let (color, distance) = values.split_at(width * height * 4);
                return Ok((
                    Array3::from_shape_vec((height, width, 4), color.to_vec())?,
                    Array2::from_shape_vec((height, width), distance.to_vec())?,
                ));
            }
        }
        bail!("the GPU does not finish the scene")
    }

    /// Makes the buffers for a drawing of `moment`.
    fn buffers(&self, moment: &Moment) -> Buffers {
        let pixels = (moment.size[0] * moment.size[1]) as u64;
        let filled = |contents: &[u8]| {
            self.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: None,
                    contents,
                    usage: wgpu::BufferUsages::STORAGE,
                })
        };
        let empty = |size, usage| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let drawn = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC;
        Buffers {
            bound: [
                filled(bytemuck::cast_slice(&moment.lights)),
                filled(bytemuck::cast_slice(&moment.cards)),
                empty(pixels * 16, drawn),
                empty(pixels * 4, drawn),
            ],
            read: empty(
                pixels * 20,
                wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            ),
        }
    }

    /// Submits the drawing of the tile that starts at pixel `tile`.
    fn draw_tile(&self, moment: &Moment, pass: Pass, tile: [usize; 2], buffers: &Buffers) {
        let mut numbers = moment.numbers.to_vec();
        numbers.extend([tile[0] as f32, tile[1] as f32, pass as u32 as f32, 0.0]);
        let uniform = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents: bytemuck::cast_slice(&numbers),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let entries: Vec<_> = std::iter::once(&uniform)
            .chain(&buffers.bound)
            .zip(0..)
            .map(|(buffer, binding)| wgpu::BindGroupEntry {
                binding,
                resource: buffer.as_entire_binding(),
            })
            .collect();
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut compute = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            compute.set_pipeline(&self.pipeline);
            compute.set_bind_group(0, &group, &[]);
            compute.dispatch_workgroups((TILE / 8) as u32, (TILE / 8) as u32, 1);
        }
        self.queue.submit([encoder.finish()]);
    }

    /// Waits for the drawing and returns the colour of all pixels followed by their distance.
    ///
    /// # Errors
    /// Returns an error when the GPU fails.
    fn read(&self, buffers: &Buffers, pixels: usize) -> Result<Vec<f32>> {
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let [_, _, color, distance] = &buffers.bound;
        let split = (pixels * 16) as u64;
        encoder.copy_buffer_to_buffer(color, 0, &buffers.read, 0, split);
        encoder.copy_buffer_to_buffer(distance, 0, &buffers.read, split, (pixels * 4) as u64);
        self.queue.submit([encoder.finish()]);
        let (sender, receiver) = std::sync::mpsc::channel();
        buffers
            .read
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                // The receiver is gone only when waiting for the GPU has failed already.
                sender.send(result).ok();
            });
        self.device.poll(wgpu::PollType::wait_indefinitely())?;
        receiver
            .recv()
            .context("the GPU did not return the scene")??;
        let values = bytemuck::cast_slice(&buffers.read.slice(..).get_mapped_range()?).to_vec();
        buffers.read.unmap();
        Ok(values)
    }
}
