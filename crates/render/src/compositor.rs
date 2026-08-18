//! The composite, on the GPU, with no window.
//!
//! # The canvas is a parameter
//!
//! [`Compositor::compose`] takes the size it is asked for. One project renders to
//! 1920x1080 and to 1080x1920 through this one path, which is the whole promise
//! of the sprint. Nothing here reads a canvas size out of a document, because a
//! document does not have one.
//!
//! # 🔴 The readback pads its rows, and the padding lands on the VERTICAL cut
//!
//! `wgpu` copies a texture into a buffer with rows aligned to 256 bytes. The wide
//! canvas is 1920 pixels, which is 7680 bytes, and 7680 divides by 256 exactly:
//! **the wide export would never have shown this fault.** The tall canvas is 1080
//! pixels, which is 4320 bytes, and 4320 does not divide by 256. Its rows arrive
//! padded to 4352, and a copy that ignores that shears the picture a little
//! further on every line.
//!
//! `CLAUDE.md` predicted this before a line of it existed. It is worth saying why
//! it matters here: **the trap is invisible in the 16:9 export and ruins the 9:16
//! one.** A project that tested one aspect would ship the other one broken.

use std::sync::Arc;

use vedit_media::Frame;
use wgpu::util::DeviceExt as _;

use crate::layout::Placement;

/// A picture and where it goes on the canvas.
pub struct Layer<'a> {
    /// The decoded picture.
    pub frame: &'a Frame,
    /// Where it lands, in pixels of the canvas.
    pub placement: Placement,
}

/// Why a composite did not happen.
#[derive(Debug, thiserror::Error)]
pub enum ComposeError {
    /// No GPU that this build can use.
    #[error(
        "no usable GPU adapter: {0}. The composite needs Vulkan, DX12 or GL. \
         Check the driver, and on WSL check that /dev/dri exists"
    )]
    NoAdapter(String),
    /// The GPU refused to open a device.
    #[error("the GPU refused a device: {0}")]
    NoDevice(String),
    /// The canvas has no area.
    #[error("a canvas of {0}x{1} has no pixels to draw on")]
    EmptyCanvas(u32, u32),
    /// The frame does not hold the bytes its size needs.
    #[error("a {width}x{height} frame needs {expected} bytes and carries {got}")]
    BrokenFrame {
        /// Width in pixels.
        width: u32,
        /// Height in pixels.
        height: u32,
        /// How many bytes one frame needs.
        expected: usize,
        /// How many bytes it carries.
        got: usize,
    },
    /// The picture could not be read back out of the GPU.
    #[error("the composite could not be read back: {0}")]
    Readback(String),
}

/// One composited picture, ready for a window or for an encoder.
#[derive(Clone, PartialEq, Eq)]
pub struct Canvas {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Red, green, blue and alpha, one byte each, row by row, with NO padding.
    pub rgba: Vec<u8>,
}

impl std::fmt::Debug for Canvas {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Canvas")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("bytes", &self.rgba.len())
            .finish()
    }
}

impl Canvas {
    /// The colour at a pixel, as red, green, blue and alpha.
    #[must_use]
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let at = (y as usize * self.width as usize + x as usize) * 4;
        self.rgba.get(at..at + 4)?.try_into().ok()
    }
}

/// One vertex of one layer quad.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Vertex {
    /// Clip space, -1 to 1.
    position: [f32; 2],
    /// Texture space, 0 to 1.
    uv: [f32; 2],
    /// How solid this layer is drawn.
    opacity: f32,
}

const SHADER: &str = r"
struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) opacity: f32,
};

@vertex
fn vertex_main(
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) opacity: f32,
) -> VertexOut {
    var out: VertexOut;
    out.position = vec4<f32>(position, 0.0, 1.0);
    out.uv = uv;
    out.opacity = opacity;
    return out;
}

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var picture_sampler: sampler;

@fragment
fn fragment_main(in: VertexOut) -> @location(0) vec4<f32> {
    let colour = textureSample(picture, picture_sampler, in.uv);
    return vec4<f32>(colour.rgb, colour.a * in.opacity);
}
";

/// A GPU that draws canvases and never owns a window.
pub struct Compositor {
    device: Arc<wgpu::Device>,
    queue: Arc<wgpu::Queue>,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// What the adapter calls itself. The UI shows it, so a fault has a name.
    adapter: String,
}

impl Compositor {
    /// Open a GPU with no window attached.
    ///
    /// # Errors
    ///
    /// Returns [`ComposeError`] when no adapter answers, or when the GPU refuses
    /// to open a device.
    pub fn new() -> Result<Self, ComposeError> {
        pollster::block_on(Self::open())
    }

    async fn open() -> Result<Self, ComposeError> {
        // OpenGL is left out for the same measured reason as in the app: under
        // WSLg it answers and then loses the device.
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN | wgpu::Backends::DX12 | wgpu::Backends::METAL,
            ..Default::default()
        });
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: None,
            })
            .await
            .map_err(|error| ComposeError::NoAdapter(error.to_string()))?;
        let name = adapter.get_info().name;

        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("vedit-compositor"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_defaults(),
                memory_hints: wgpu::MemoryHints::Performance,
                trace: wgpu::Trace::Off,
            })
            .await
            .map_err(|error| ComposeError::NoDevice(error.to_string()))?;

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vedit-composite"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vedit-layer"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vedit-composite"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vedit-composite"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: size_of::<Vertex>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32],
                }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8UnormSrgb,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("vedit-layer"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        Ok(Self {
            device: Arc::new(device),
            queue: Arc::new(queue),
            pipeline,
            layout,
            sampler,
            adapter: name,
        })
    }

    /// What the GPU calls itself.
    #[must_use]
    pub fn adapter(&self) -> &str {
        &self.adapter
    }

    /// Draw the layers onto a canvas of the size asked for.
    ///
    /// The canvas starts black and opaque, so an export never carries a
    /// transparent hole into an encoder that cannot express one.
    ///
    /// # Errors
    ///
    /// Returns [`ComposeError`] when the canvas has no area, when a frame does
    /// not carry the bytes its size needs, or when the readback fails.
    pub fn compose(&self, layers: &[Layer], canvas: (u32, u32)) -> Result<Canvas, ComposeError> {
        let (width, height) = canvas;
        if width == 0 || height == 0 {
            return Err(ComposeError::EmptyCanvas(width, height));
        }

        let target = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vedit-canvas"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());

        // Build every layer's texture and quad before the pass starts.
        let mut drawn = Vec::with_capacity(layers.len());
        for layer in layers {
            drawn.push(self.prepare(layer, canvas)?);
        }

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("vedit-composite"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("vedit-composite"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pipeline);
            for (vertices, bind_group) in &drawn {
                pass.set_bind_group(0, bind_group, &[]);
                pass.set_vertex_buffer(0, vertices.slice(..));
                pass.draw(0..6, 0..1);
            }
        }

        self.read_back(encoder, &target, canvas)
    }

    /// Upload one frame and work out the six vertices of its quad.
    fn prepare(
        &self,
        layer: &Layer,
        canvas: (u32, u32),
    ) -> Result<(wgpu::Buffer, wgpu::BindGroup), ComposeError> {
        let frame = layer.frame;
        let expected = frame.width as usize * frame.height as usize * 4;
        if frame.rgba.len() != expected {
            return Err(ComposeError::BrokenFrame {
                width: frame.width,
                height: frame.height,
                expected,
                got: frame.rgba.len(),
            });
        }

        let texture = self.device.create_texture_with_data(
            &self.queue,
            &wgpu::TextureDescriptor {
                label: Some("vedit-layer"),
                size: wgpu::Extent3d {
                    width: frame.width,
                    height: frame.height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &frame.rgba,
        );
        let texture_view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vedit-layer"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&texture_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });

        let vertices = quad(layer.placement, canvas);
        let buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("vedit-layer"),
                contents: bytemuck::cast_slice(&vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
        Ok((buffer, bind_group))
    }

    /// Copy the canvas out of the GPU, and take the row padding back off.
    fn read_back(
        &self,
        mut encoder: wgpu::CommandEncoder,
        target: &wgpu::Texture,
        canvas: (u32, u32),
    ) -> Result<Canvas, ComposeError> {
        let (width, height) = canvas;
        let tight = width as usize * 4;
        // 🔴 The rule that shears the vertical export if it is ignored.
        let padded = tight.div_ceil(256) * 256;

        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vedit-readback"),
            size: (padded * height as usize) as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(u32::try_from(padded).unwrap_or(0)),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));

        let slice = buffer.slice(..);
        let (sender, receiver) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        self.device
            .poll(wgpu::PollType::Wait)
            .map_err(|error| ComposeError::Readback(error.to_string()))?;
        receiver
            .recv()
            .map_err(|error| ComposeError::Readback(error.to_string()))?
            .map_err(|error| ComposeError::Readback(error.to_string()))?;

        let mapped = slice.get_mapped_range();
        let mut rgba = Vec::with_capacity(tight * height as usize);
        // Copy ROW BY ROW and drop the padding. A single copy of the whole buffer
        // shears the picture by a few pixels more on every line.
        for row in 0..height as usize {
            let from = row * padded;
            rgba.extend_from_slice(&mapped[from..from + tight]);
        }
        drop(mapped);
        buffer.unmap();

        Ok(Canvas {
            width,
            height,
            rgba,
        })
    }
}

/// The six vertices of one layer, in clip space.
fn quad(placement: Placement, canvas: (u32, u32)) -> [Vertex; 6] {
    let (canvas_w, canvas_h) = (canvas.0.max(1) as f32, canvas.1.max(1) as f32);
    let (half_w, half_h) = (placement.width / 2.0, placement.height / 2.0);
    let turn = placement.rotation_deg.to_radians();
    let (sin, cos) = turn.sin_cos();

    // The four corners, turned about the centre and moved into place.
    let corner = |dx: f32, dy: f32| -> [f32; 2] {
        let x = placement.centre_x + dx * cos - dy * sin;
        let y = placement.centre_y + dx * sin + dy * cos;
        // Pixels into clip space. The vertical axis points the other way.
        [x / canvas_w * 2.0 - 1.0, 1.0 - y / canvas_h * 2.0]
    };

    let top_left = corner(-half_w, -half_h);
    let top_right = corner(half_w, -half_h);
    let bottom_left = corner(-half_w, half_h);
    let bottom_right = corner(half_w, half_h);
    let opacity = placement.opacity;

    let vertex = |position: [f32; 2], uv: [f32; 2]| Vertex {
        position,
        uv,
        opacity,
    };

    // 🔑 **The crop IS the `uv` range, and that is the whole of `TASK-0502`.**
    // A quad has always read 0.0 to 1.0 of its texture. Reading a sub rectangle
    // instead needs no new pass, no new shader and no second texture: the sampler
    // was already doing this work with the corners set wide.
    let (u0, v0) = (placement.crop.x(), placement.crop.y());
    let (u1, v1) = (placement.crop.right(), placement.crop.bottom());
    [
        vertex(top_left, [u0, v0]),
        vertex(bottom_left, [u0, v1]),
        vertex(top_right, [u1, v0]),
        vertex(top_right, [u1, v0]),
        vertex(bottom_left, [u0, v1]),
        vertex(bottom_right, [u1, v1]),
    ]
}
