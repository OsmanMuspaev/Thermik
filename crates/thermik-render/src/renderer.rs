//! Device, surface and the frame that fills it.

use std::fmt;
use std::sync::Arc;

use glam::{Mat4, Vec3};
use thermik_platform::Window;
use wgpu::util::DeviceExt;

use crate::mesh::{self, Vertex};
use crate::uniforms::Uniforms;

/// The shader every draw call in this milestone uses.
const SHADER: &str = include_str!("shader.wgsl");

/// Depth format with enough precision that a cube of edge one shows no fighting.
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// The background the frame starts from.
const CLEAR_COLOR: wgpu::Color = wgpu::Color {
    r: 0.02,
    g: 0.03,
    b: 0.05,
    a: 1.0,
};

/// Why the renderer could not be created.
#[derive(Debug)]
pub enum RendererError {
    /// The window could not be used as a drawing target.
    Surface(wgpu::CreateSurfaceError),
    /// No graphics adapter accepted the surface.
    Adapter(wgpu::RequestAdapterError),
    /// The adapter refused to hand out a device.
    Device(wgpu::RequestDeviceError),
    /// The surface reports no supported format, which means it is not usable at all.
    NoFormat,
}

impl fmt::Display for RendererError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Surface(error) => write!(
                formatter,
                "the window could not be turned into a drawing surface: {error}.\n\
                 What to do: check that the window was created on the main thread."
            ),
            Self::Adapter(error) => write!(
                formatter,
                "no graphics adapter can draw into this window: {error}.\n\
                 What to do: check that the machine has a Metal-capable GPU and that no other \
                 process has taken it over."
            ),
            Self::Device(error) => write!(
                formatter,
                "the graphics adapter refused to create a device: {error}.\n\
                 What to do: restart the application; if it keeps failing, the adapter is out of \
                 memory or has been reset by the driver."
            ),
            Self::NoFormat => write!(
                formatter,
                "the surface supports no texture format, so nothing can be drawn into it.\n\
                 What to do: report this with the adapter name printed by the probe example."
            ),
        }
    }
}

impl std::error::Error for RendererError {}

/// Why a frame could not be drawn.
#[derive(Debug)]
pub enum RenderError {
    /// The surface was lost and could not be recreated.
    Surface(wgpu::CreateSurfaceError),
    /// The surface rejected the frame and reported a validation error.
    Validation,
}

impl fmt::Display for RenderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Surface(error) => write!(
                formatter,
                "the drawing surface was lost and could not be recreated: {error}.\n\
                 What to do: restart the application."
            ),
            Self::Validation => write!(
                formatter,
                "the surface rejected a frame because of a validation error.\n\
                 What to do: read the validation message printed above it; it names the resource \
                 at fault."
            ),
        }
    }
}

impl std::error::Error for RenderError {}

/// Owns the graphics device and the surface, and draws one frame at a time.
pub struct Renderer {
    instance: wgpu::Instance,
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,
    uniform_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    depth: DepthTarget,
}

impl Renderer {
    /// Creates the device and the surface for `window`.
    ///
    /// The renderer keeps a shared handle to the window, because the surface must outlive the
    /// frame it was configured for.
    pub async fn new(window: Arc<Window>) -> Result<Self, RendererError> {
        // Metal, Vulkan and D3D12 read the display handle from the window at surface creation, so
        // the instance does not need one up front.
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance
            .create_surface(window.clone())
            .map_err(RendererError::Surface)?;

        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            })
            .await
            .map_err(RendererError::Adapter)?;

        // The prototype asks for nothing beyond what a device has by default; a feature is
        // requested when a pass needs it, not in advance.
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("thermik"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                experimental_features: wgpu::ExperimentalFeatures::disabled(),
                memory_hints: wgpu::MemoryHints::default(),
                trace: wgpu::Trace::Off,
            })
            .await
            .map_err(RendererError::Device)?;

        let (width, height) = window.size();
        let capabilities = surface.get_capabilities(&adapter);

        // An sRGB format makes the shader's linear colours land on screen unchanged.
        let format = capabilities
            .formats
            .iter()
            .copied()
            .find(wgpu::TextureFormat::is_srgb)
            .or_else(|| capabilities.formats.first().copied())
            .ok_or(RendererError::NoFormat)?;

        let alpha_mode = capabilities
            .alpha_modes
            .first()
            .copied()
            .unwrap_or(wgpu::CompositeAlphaMode::Auto);

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: width.max(1),
            height: height.max(1),
            // Fifo never tears and is the only mode every backend is required to support.
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 2,
            alpha_mode,
            view_formats: Vec::new(),
        };

        surface.configure(&device, &config);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("thermik shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("thermik uniforms"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("thermik"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("thermik main"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(Vertex::LAYOUT)],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let (vertices, indices) = mesh::cube();

        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("thermik vertices"),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });

        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("thermik indices"),
            contents: bytemuck::cast_slice(&indices),
            usage: wgpu::BufferUsages::INDEX,
        });

        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("thermik uniforms"),
            size: size_of::<Uniforms>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("thermik uniforms"),
            layout: &bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            }],
        });

        let depth = DepthTarget::new(&device, config.width, config.height);

        let renderer = Self {
            instance,
            window,
            surface,
            device,
            queue,
            config,
            pipeline,
            vertex_buffer,
            index_buffer,
            index_count: indices.len() as u32,
            uniform_buffer,
            bind_group,
            depth,
        };

        renderer.write_uniforms();
        Ok(renderer)
    }

    /// Size of the drawing area in physical pixels.
    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    /// Width divided by height, as the projection matrix wants it.
    pub fn aspect(&self) -> f32 {
        self.config.width as f32 / self.config.height as f32
    }

    /// Rebuilds the surface and the depth texture for a new window size.
    ///
    /// A zero size means the window is minimised: the surface cannot be configured with it, and
    /// the next frame is skipped until it comes back.
    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
        self.depth = DepthTarget::new(&self.device, width, height);
        self.write_uniforms();
    }

    /// Draws and presents one frame.
    pub fn render(&mut self) -> Result<(), RenderError> {
        if self.config.width == 0 || self.config.height == 0 {
            return Ok(());
        }

        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&self.device, &self.config);
                return Ok(());
            }
            // Nothing to show: the frame is dropped rather than drawn into a hidden surface.
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                // macOS drops the drawable when the display or its resolution changes; a fresh
                // surface on the same window is enough to recover.
                self.surface = self
                    .instance
                    .create_surface(self.window.clone())
                    .map_err(RenderError::Surface)?;
                self.surface.configure(&self.device, &self.config);
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Validation => return Err(RenderError::Validation),
        };

        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("thermik frame"),
            });

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("thermik main pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(CLEAR_COLOR),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth.view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });

            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
            pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..self.index_count, 0, 0..1);
        }

        self.queue.submit(Some(encoder.finish()));
        self.queue.present(frame);
        Ok(())
    }

    /// Uploads the matrices the shader reads.
    ///
    /// The camera is still fixed: it moves to the caller with the orbit control in the next
    /// step, which is why this takes no arguments yet.
    fn write_uniforms(&self) {
        // The DirectX depth range, 0 to 1, is the one wgpu expects; the OpenGL range would put
        // half the cube behind the near plane.
        let projection = glam::camera::rh::proj::directx::perspective(
            45f32.to_radians(),
            self.aspect(),
            0.1,
            100.0,
        );
        let view =
            glam::camera::rh::view::look_at_mat4(Vec3::new(2.4, 1.8, 2.8), Vec3::ZERO, Vec3::Y);
        // Turned off the axes, otherwise a cube seen head-on is a square.
        let model = Mat4::from_rotation_x(0.45) * Mat4::from_rotation_y(0.65);

        let uniforms = Uniforms {
            view_projection: (projection * view).to_cols_array_2d(),
            model: model.to_cols_array_2d(),
        };

        self.queue
            .write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(&uniforms));
    }
}

/// The depth texture, recreated whenever the surface size changes.
struct DepthTarget {
    /// Kept alive by the view in practice, but owning it states the dependency plainly.
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
}

impl DepthTarget {
    fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("thermik depth"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            _texture: texture,
            view,
        }
    }
}
