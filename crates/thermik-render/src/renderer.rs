//! Device, surface, pipelines and the frame that fills them.
//!
//! The renderer knows nothing about the scene: it receives a [`FrameData`] that the caller
//! extracted from the scene, and draws it. That boundary is what keeps `thermik-core` free of
//! `wgpu` and lets the renderer be replaced without touching the scene.

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Mat4, Vec3};
use thermik_core::{MaterialData, MaterialId, MeshData, MeshId, TextureData, Vertex};
use wgpu::rwh::{HasDisplayHandle, HasWindowHandle};
use wgpu::util::DeviceExt;

use crate::texture;

/// The shader every draw call uses.
const SHADER: &str = include_str!("shader.wgsl");

/// Depth format with enough precision that a cube of edge one shows no fighting.
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Most point lights the shader evaluates. The uniform array is fixed at this size, and the
/// extraction stops adding lights beyond it.
pub const MAX_POINT_LIGHTS: usize = 8;

/// Exposure multiplier applied before tone mapping.
///
/// It is a constant in one place rather than a number in the shader: the public API for exposure
/// arrives with the milestone that needs it, but there must be a single value to change.
const EXPOSURE: f32 = 1.0;

/// Ambient light from above, standing in for the sky.
const AMBIENT_SKY: [f32; 3] = [0.060, 0.075, 0.100];

/// Ambient light from below, standing in for bounced ground light.
const AMBIENT_GROUND: [f32; 3] = [0.025, 0.022, 0.020];

/// Multiplier on both ambient terms; one value so the whole term can be dimmed at once.
const AMBIENT_STRENGTH: f32 = 1.0;

/// The background the frame starts from.
const CLEAR_COLOR: wgpu::Color = wgpu::Color {
    r: 0.02,
    g: 0.03,
    b: 0.05,
    a: 1.0,
};

/// How `wgpu` reads a [`Vertex`] buffer.
const VERTEX_LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: size_of::<Vertex>() as wgpu::BufferAddress,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2],
};

/// One thing to draw this frame, extracted from the scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawItem {
    /// Geometry to draw.
    pub mesh: MeshId,
    /// Material to draw it with.
    pub material: MaterialId,
    /// World transform of the object.
    pub transform: Mat4,
    /// Draw layer; higher layers are drawn later and cover lower ones.
    pub layer: i16,
}

/// One directional light, extracted from the scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DirectionalLightItem {
    /// Direction the light travels, from the source toward the scene. Unit length.
    pub direction: Vec3,
    /// Linear RGB colour.
    pub color: Vec3,
    /// Brightness multiplier.
    pub intensity: f32,
}

/// One point light, extracted from the scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointLightItem {
    /// Position in world units.
    pub position: Vec3,
    /// Linear RGB colour.
    pub color: Vec3,
    /// Brightness multiplier before the distance falloff.
    pub intensity: f32,
    /// Distance at which the light reaches zero, in world units.
    pub radius: f32,
}

/// The lights of one frame.
pub struct Lights<'a> {
    /// The single directional light; several are not supported in M3.
    pub sun: Option<DirectionalLightItem>,
    /// Point lights, at most [`MAX_POINT_LIGHTS`]; the rest are ignored by the renderer.
    pub points: &'a [PointLightItem],
}

/// Everything one frame needs from the scene.
pub struct FrameData<'a> {
    /// Projection times view, from the active camera.
    pub view_projection: Mat4,
    /// Camera position in world units, for the view vector of the BRDF.
    pub camera_position: Vec3,
    /// Objects to draw, in any order; the renderer sorts them by layer.
    pub items: &'a [DrawItem],
    /// Lights that reach the frame.
    pub lights: Lights<'a>,
}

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
    /// The surface offers no sRGB format, so the frame cannot be encoded exactly once.
    NoSrgbFormat,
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
            Self::NoSrgbFormat => write!(
                formatter,
                "the surface offers no sRGB format, so the shader's linear colour cannot be \
                 encoded exactly once.\n\
                 What to do: report this with the adapter name printed by the probe example; \
                 drawing into a linear format would either wash the picture out or need a second \
                 encoding step, and both are worse than stopping here."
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
    /// A draw item names a mesh that was never uploaded.
    MissingMesh(MeshId),
    /// A draw item names a material that was never uploaded.
    MissingMaterial(MaterialId),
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
            Self::MissingMesh(mesh) => write!(
                formatter,
                "the scene asks to draw mesh {} but it was never uploaded.\n\
                 What to do: load the model through the application so its meshes reach the \
                 renderer before the first frame.",
                mesh.0
            ),
            Self::MissingMaterial(material) => write!(
                formatter,
                "the scene asks for material {} but it was never uploaded.\n\
                 What to do: load the model through the application so its materials reach the \
                 renderer before the first frame.",
                material.0
            ),
        }
    }
}

impl std::error::Error for RenderError {}

/// Recreates the surface after the platform has dropped it.
type SurfaceFactory =
    Box<dyn Fn(&wgpu::Instance) -> Result<wgpu::Surface<'static>, wgpu::CreateSurfaceError>>;

/// Owns the graphics device and the surface, and draws one frame at a time.
pub struct Renderer {
    instance: wgpu::Instance,
    surface: wgpu::Surface<'static>,
    surface_factory: SurfaceFactory,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    texture_layout: wgpu::BindGroupLayout,
    frame_buffer: wgpu::Buffer,
    frame_bind_group: wgpu::BindGroup,
    object_layout: wgpu::BindGroupLayout,
    object_buffer: wgpu::Buffer,
    object_bind_group: wgpu::BindGroup,
    object_capacity: u32,
    object_stride: u32,
    depth: DepthTarget,
    meshes: HashMap<MeshId, GpuMesh>,
    materials: HashMap<MaterialId, GpuMaterial>,
}

impl Renderer {
    /// Creates the device and the surface for `window`.
    ///
    /// The window handle is kept so that a lost surface can be recreated on the same window;
    /// nothing else about the window is used here. `width` and `height` are the drawable size in
    /// physical pixels.
    pub async fn new<W>(window: Arc<W>, width: u32, height: u32) -> Result<Self, RendererError>
    where
        W: HasWindowHandle + HasDisplayHandle + Send + Sync + 'static,
    {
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

        // A feature is requested when a pass needs it, not in advance.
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

        let (width, height) = (width.max(1), height.max(1));
        let capabilities = surface.get_capabilities(&adapter);

        // Chosen: an sRGB surface, with the shader writing linear colour. The hardware then
        // performs the only encoding step in the frame, so the shader cannot double-encode by
        // accident. There is deliberately no fallback to a linear format: the shader would have
        // to encode, and the two paths would drift apart.
        let format = capabilities
            .formats
            .iter()
            .copied()
            .find(wgpu::TextureFormat::is_srgb)
            .ok_or(RendererError::NoSrgbFormat)?;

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

        let frame_layout = buffer_layout(&device, "thermik frame", false);
        let object_layout = buffer_layout(&device, "thermik object", true);
        let texture_layout = texture_layout(&device);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("thermik shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("thermik"),
            bind_group_layouts: &[
                Some(&frame_layout),
                Some(&object_layout),
                Some(&texture_layout),
            ],
            immediate_size: 0,
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("thermik main"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(VERTEX_LAYOUT)],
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

        let frame_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("thermik frame uniforms"),
            size: size_of::<FrameUniforms>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let frame_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("thermik frame uniforms"),
            layout: &frame_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: frame_buffer.as_entire_binding(),
            }],
        });

        // One object slot is enough for an empty frame and avoids a zero-sized buffer.
        let object_capacity = 1;
        let object_stride = align_up(
            size_of::<ObjectUniforms>() as u32,
            device.limits().min_uniform_buffer_offset_alignment,
        );
        let object_buffer = object_buffer(&device, object_stride, object_capacity);
        let object_bind_group = object_bind_group(&device, &object_layout, &object_buffer);

        let depth = DepthTarget::new(&device, config.width, config.height);

        let factory_window = window.clone();
        let surface_factory = Box::new(
            move |instance: &wgpu::Instance| -> Result<
                wgpu::Surface<'static>,
                wgpu::CreateSurfaceError,
            > { instance.create_surface(factory_window.clone()) },
        );

        Ok(Self {
            instance,
            surface,
            surface_factory,
            device,
            queue,
            config,
            pipeline,
            texture_layout,
            frame_buffer,
            frame_bind_group,
            object_layout,
            object_buffer,
            object_bind_group,
            object_capacity,
            object_stride,
            depth,
            meshes: HashMap::new(),
            materials: HashMap::new(),
        })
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
    }

    /// Uploads a mesh, replacing any earlier upload with the same handle.
    pub fn upload_mesh(&mut self, id: MeshId, mesh: &MeshData) {
        if mesh.vertices.is_empty() || mesh.indices.is_empty() {
            self.meshes.remove(&id);
            return;
        }
        let vertex_buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("thermik vertices"),
                contents: bytemuck::cast_slice(&mesh.vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
        let index_buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("thermik indices"),
                contents: bytemuck::cast_slice(&mesh.indices),
                usage: wgpu::BufferUsages::INDEX,
            });
        self.meshes.insert(
            id,
            GpuMesh {
                vertex_buffer,
                index_buffer,
                index_count: mesh.indices.len() as u32,
            },
        );
    }

    /// Uploads a material and its textures, replacing any earlier upload with the same handle.
    pub fn upload_material(
        &mut self,
        id: MaterialId,
        material: &MaterialData,
        base_color: Option<&TextureData>,
        metallic_roughness: Option<&TextureData>,
    ) {
        let base_color = match base_color {
            Some(data) => texture::create(&self.device, &self.queue, "thermik base colour", data),
            None => texture::create(
                &self.device,
                &self.queue,
                "thermik white",
                &TextureData {
                    width: 1,
                    height: 1,
                    pixels: vec![255, 255, 255, 255],
                    color_space: thermik_core::TextureColorSpace::Srgb,
                },
            ),
        };
        // A white pixel in every channel is the neutral element of both factors: G and B of 255
        // mean roughness and metallic of one, so an absent texture leaves the factors untouched.
        let metallic_roughness = match metallic_roughness {
            Some(data) => texture::create(
                &self.device,
                &self.queue,
                "thermik metallic roughness",
                data,
            ),
            None => texture::create(
                &self.device,
                &self.queue,
                "thermik white linear",
                &TextureData {
                    width: 1,
                    height: 1,
                    pixels: vec![255, 255, 255, 255],
                    color_space: thermik_core::TextureColorSpace::Linear,
                },
            ),
        };
        let bind_group = texture::bind_group(
            &self.device,
            &self.texture_layout,
            "thermik material",
            &base_color,
            &metallic_roughness,
        );
        self.materials.insert(
            id,
            GpuMaterial {
                base_color: material.base_color,
                metallic: material.metallic,
                roughness: material.roughness,
                bind_group,
            },
        );
    }

    /// Draws and presents one frame.
    pub fn render(&mut self, frame: &FrameData<'_>) -> Result<(), RenderError> {
        if self.config.width == 0 || self.config.height == 0 {
            return Ok(());
        }

        let order = draw_order(frame.items);
        self.ensure_object_capacity(order.len());

        self.queue.write_buffer(
            &self.frame_buffer,
            0,
            bytemuck::bytes_of(&frame_uniforms(frame)),
        );
        for (index, item) in order.iter().enumerate() {
            let material = self
                .materials
                .get(&item.material)
                .ok_or(RenderError::MissingMaterial(item.material))?;
            let uniforms = ObjectUniforms {
                model: item.transform.to_cols_array_2d(),
                normal: normal_matrix_uniform(item.transform),
                base_color: material.base_color,
                factors: [material.metallic, material.roughness, 0.0, 0.0],
            };
            let offset = index as u64 * self.object_stride as u64;
            self.queue
                .write_buffer(&self.object_buffer, offset, bytemuck::bytes_of(&uniforms));
        }

        let frame_texture = match self.surface.get_current_texture() {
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
                let surface =
                    (self.surface_factory)(&self.instance).map_err(RenderError::Surface)?;
                self.surface = surface;
                self.surface.configure(&self.device, &self.config);
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Validation => return Err(RenderError::Validation),
        };

        let view = frame_texture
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
            pass.set_bind_group(0, &self.frame_bind_group, &[]);
            for (index, item) in order.iter().enumerate() {
                let mesh = self
                    .meshes
                    .get(&item.mesh)
                    .ok_or(RenderError::MissingMesh(item.mesh))?;
                let material = self
                    .materials
                    .get(&item.material)
                    .ok_or(RenderError::MissingMaterial(item.material))?;
                let offset = index as u32 * self.object_stride;
                pass.set_bind_group(1, &self.object_bind_group, &[offset]);
                pass.set_bind_group(2, &material.bind_group, &[]);
                pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                pass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..mesh.index_count, 0, 0..1);
            }
        }

        self.queue.submit(Some(encoder.finish()));
        self.queue.present(frame_texture);
        Ok(())
    }

    fn ensure_object_capacity(&mut self, count: usize) {
        let needed = count.max(1) as u32;
        if needed <= self.object_capacity {
            return;
        }
        self.object_capacity = needed;
        self.object_buffer = object_buffer(&self.device, self.object_stride, needed);
        self.object_bind_group =
            object_bind_group(&self.device, &self.object_layout, &self.object_buffer);
    }
}

/// Sorts draw items by layer, keeping the extraction order within a layer.
fn draw_order(items: &[DrawItem]) -> Vec<&DrawItem> {
    let mut ordered: Vec<&DrawItem> = items.iter().collect();
    ordered.sort_by_key(|item| item.layer);
    ordered
}

fn buffer_layout(
    device: &wgpu::Device,
    label: &str,
    has_dynamic_offset: bool,
) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset,
                min_binding_size: None,
            },
            count: None,
        }],
    })
}

fn texture_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("thermik texture"),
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
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    })
}

fn object_buffer(device: &wgpu::Device, stride: u32, capacity: u32) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("thermik object uniforms"),
        size: stride as wgpu::BufferAddress * capacity as wgpu::BufferAddress,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn object_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    buffer: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("thermik object uniforms"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer,
                offset: 0,
                size: wgpu::BufferSize::new(size_of::<ObjectUniforms>() as u64),
            }),
        }],
    })
}

fn align_up(value: u32, alignment: u32) -> u32 {
    value.div_ceil(alignment) * alignment
}

/// The per-frame uniforms the vertex and fragment shaders read.
///
/// Every member is 16-byte aligned or sits in a 16-byte slot, which is what the uniform address
/// space of WGSL requires; a `vec3` in an array would otherwise be padded behind our back and the
/// data would arrive shifted with no compile error.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct FrameUniforms {
    view_projection: [[f32; 4]; 4],
    light_view_projection: [[f32; 4]; 4],
    camera_position: [f32; 4],
    exposure: f32,
    ambient_strength: f32,
    shadow_texel: f32,
    shadow_normal_offset: f32,
    ambient_sky: [f32; 4],
    ambient_ground: [f32; 4],
    sun: SunUniform,
    counts: [u32; 4],
    points: [PointUniform; MAX_POINT_LIGHTS],
}

/// One directional light in uniform layout: direction and intensity in one vec4, colour in the
/// next. The fourth component of the colour is unused but keeps the stride at 16 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct SunUniform {
    direction_intensity: [f32; 4],
    color: [f32; 4],
}

/// One point light in uniform layout: position and radius in one vec4, colour and intensity in
/// the next.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct PointUniform {
    position_radius: [f32; 4],
    color_intensity: [f32; 4],
}

fn frame_uniforms(frame: &FrameData<'_>) -> FrameUniforms {
    let sun = frame.lights.sun.unwrap_or(DirectionalLightItem {
        direction: Vec3::NEG_Y,
        color: Vec3::ZERO,
        intensity: 0.0,
    });
    let point_count = frame.lights.points.len().min(MAX_POINT_LIGHTS);
    let mut points = [PointUniform::zeroed(); MAX_POINT_LIGHTS];
    for (slot, light) in points.iter_mut().zip(&frame.lights.points[..point_count]) {
        *slot = PointUniform {
            position_radius: [
                light.position.x,
                light.position.y,
                light.position.z,
                light.radius,
            ],
            color_intensity: [light.color.x, light.color.y, light.color.z, light.intensity],
        };
    }

    FrameUniforms {
        view_projection: frame.view_projection.to_cols_array_2d(),
        // The shadow pass fills this in; until then the identity keeps the field harmless.
        light_view_projection: Mat4::IDENTITY.to_cols_array_2d(),
        camera_position: frame.camera_position.extend(1.0).to_array(),
        exposure: EXPOSURE,
        ambient_strength: AMBIENT_STRENGTH,
        shadow_texel: 0.0,
        shadow_normal_offset: 0.0,
        ambient_sky: [AMBIENT_SKY[0], AMBIENT_SKY[1], AMBIENT_SKY[2], 0.0],
        ambient_ground: [AMBIENT_GROUND[0], AMBIENT_GROUND[1], AMBIENT_GROUND[2], 0.0],
        sun: SunUniform {
            direction_intensity: [
                sun.direction.x,
                sun.direction.y,
                sun.direction.z,
                sun.intensity,
            ],
            color: [sun.color.x, sun.color.y, sun.color.z, 0.0],
        },
        counts: [
            u32::from(frame.lights.sun.is_some()),
            point_count as u32,
            0,
            0,
        ],
        points,
    }
}

/// The per-object uniforms the vertex and fragment shaders read.
///
/// The normal matrix is a 3 by 3 matrix stored as three 16-byte columns, the stride WGSL uses in
/// the uniform address space.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct ObjectUniforms {
    model: [[f32; 4]; 4],
    normal: [[f32; 4]; 3],
    base_color: [f32; 4],
    /// Metallic and roughness factors from the material; the last two are padding.
    factors: [f32; 4],
}

/// The matrix that keeps normals perpendicular to the surface under non-uniform scale.
///
/// A normal is a covector: it transforms by the inverse transpose of the model's linear part.
/// Multiplying it by the model matrix, as M2 did, tilts it wrongly whenever the scale differs
/// per axis, and the lighting follows the wrong direction.
fn normal_matrix(model: Mat4) -> Mat3 {
    let linear = Mat3::from_mat4(model);
    linear.try_inverse().unwrap_or(linear).transpose()
}

fn normal_matrix_uniform(model: Mat4) -> [[f32; 4]; 3] {
    let columns = normal_matrix(model).to_cols_array_2d();
    [
        [columns[0][0], columns[0][1], columns[0][2], 0.0],
        [columns[1][0], columns[1][1], columns[1][2], 0.0],
        [columns[2][0], columns[2][1], columns[2][2], 0.0],
    ]
}

struct GpuMesh {
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,
}

struct GpuMaterial {
    base_color: [f32; 4],
    metallic: f32,
    roughness: f32,
    bind_group: wgpu::BindGroup,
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

#[cfg(test)]
mod tests {
    use super::*;

    fn item(mesh: u32, layer: i16) -> DrawItem {
        DrawItem {
            mesh: MeshId(mesh),
            material: MaterialId(0),
            transform: Mat4::IDENTITY,
            layer,
        }
    }

    #[test]
    fn draw_items_are_ordered_by_layer() {
        let items = [item(1, 2), item(2, 0), item(3, 1), item(4, 0)];
        let ordered = draw_order(&items);
        let layers: Vec<i16> = ordered.iter().map(|item| item.layer).collect();
        assert_eq!(layers, vec![0, 0, 1, 2]);
    }

    #[test]
    fn items_in_one_layer_keep_their_order() {
        let items = [item(1, 0), item(2, 0), item(3, 0)];
        let ordered = draw_order(&items);
        let meshes: Vec<u32> = ordered.iter().map(|item| item.mesh.0).collect();
        assert_eq!(meshes, vec![1, 2, 3]);
    }

    #[test]
    fn the_normal_matrix_stays_perpendicular_under_non_uniform_scale() {
        let model = Mat4::from_scale_rotation_translation(
            Vec3::new(3.0, 0.5, 1.7),
            glam::Quat::from_rotation_y(0.6) * glam::Quat::from_rotation_x(-0.3),
            Vec3::new(1.0, 2.0, 3.0),
        );
        let normal = Vec3::new(0.3, 0.8, 0.2).normalize();
        let tangent = normal.cross(Vec3::Y).normalize();

        let transformed_normal = normal_matrix(model) * normal;
        let transformed_tangent = Mat3::from_mat4(model) * tangent;

        assert!(transformed_normal.dot(transformed_tangent).abs() < 1e-5);
    }

    #[test]
    fn a_singular_model_matrix_leaves_a_finite_normal_matrix() {
        let matrix = normal_matrix(Mat4::from_scale(Vec3::new(1.0, 0.0, 1.0)));
        assert!(matrix.to_cols_array().iter().all(|value| value.is_finite()));
    }

    #[test]
    fn a_missing_mesh_names_the_handle() {
        let message = RenderError::MissingMesh(MeshId(7)).to_string();
        assert!(message.contains("mesh 7"));
        assert!(message.contains("never uploaded"));
    }
}
