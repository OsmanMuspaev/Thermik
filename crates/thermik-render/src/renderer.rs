//! Device, surface, pipelines and the frame that fills them.
//!
//! The renderer knows nothing about the scene: it receives a [`FrameData`] that the caller
//! extracted from the scene, and draws it. That boundary is what keeps `thermik-core` free of
//! `wgpu` and lets the renderer be replaced without touching the scene.

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Mat4, Vec2, Vec3};
use thermik_core::{Aabb, MaterialData, MaterialId, MeshData, MeshId, TextureData, Vertex};
use thermik_diag::FrameStats;
use wgpu::rwh::{HasDisplayHandle, HasWindowHandle};
use wgpu::util::DeviceExt;

use crate::graph::{
    GraphError, PassDesc, PassKind, RenderGraph, ResourceId, TextureDesc, TransientPool,
};
use crate::jitter::{self, JITTER_SAMPLES};
use crate::overlay::OverlayResources;
use crate::texture;
use crate::timing::PassTimer;

/// The shader that shades geometry and fills the shadow map.
const SCENE_SHADER: &str = include_str!("scene.wgsl");

/// The shader for the fullscreen passes: upscale and tone mapping.
const POST_SHADER: &str = include_str!("post.wgsl");

/// The shader that draws the diagnostics text over the tone-mapped image.
const OVERLAY_SHADER: &str = include_str!("overlay.wgsl");

/// The shader that writes motion vectors, drawn over the scene's depth buffer.
const MOTION_SHADER: &str = include_str!("motion.wgsl");

/// Depth format with enough precision that a cube of edge one shows no fighting.
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// The scene renders into half-float colour, before tone mapping.
///
/// Sixteen bits of float hold highlights far above one, which is exactly what an upscaler and a
/// tone mapper need to see; an 8-bit target would clip them at the scene pass.
const HDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// Motion vectors are two half floats: an NDC delta is small and does not need a full float.
const MOTION_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg16Float;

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

/// Side length of the directional shadow map, in texels.
const SHADOW_MAP_SIZE: u32 = 2048;

/// How far a caster is pushed along its normal during the shadow pass, in shadow texels.
///
/// A depth bias alone cannot fix shadow acne without detaching the object from its own shadow:
/// the correct amount depends on the slope, and the slope is not known per fragment. Moving the
/// caster along its normal by a couple of texels removes the acne at the source, and the small
/// constant depth bias below covers what is left.
const SHADOW_NORMAL_OFFSET_TEXELS: f32 = 2.0;

/// Extra depth bias in the shadow pass, in units of the light's depth range.
const SHADOW_DEPTH_BIAS: i32 = 2;

/// Slope-scaled depth bias for surfaces seen at a grazing angle by the light.
const SHADOW_SLOPE_BIAS: f32 = 2.0;

/// Padding added to the light-space bounds so a caster exactly on the border is not clipped.
const SHADOW_BOUNDS_PADDING: f32 = 1.05;

/// How far a motion vector is stretched in the debug view, so slow movement is visible.
const MOTION_DEBUG_GAIN: f32 = 100.0;

/// The background behind the geometry, in linear RGB.
///
/// It is added after tone mapping rather than cleared into the HDR target: it used to be the
/// surface clear, which the hardware encoded directly, and running it through the curve would
/// change a colour that is not lit in the first place.
const BACKGROUND: [f32; 3] = [0.02, 0.03, 0.05];

/// How `wgpu` reads a [`Vertex`] buffer.
const VERTEX_LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: size_of::<Vertex>() as wgpu::BufferAddress,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2],
};

/// Which diagnostic view replaces the tone-mapped frame, if any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DebugView {
    Off,
    Motion,
    Depth,
}

/// Where the last image pass writes, and therefore which pipeline it needs.
///
/// The panel samples the finished image, so with the panel open the last image pass writes
/// `COMPOSED` in [`HDR_FORMAT`]; with it closed it writes the sRGB surface. A pipeline is built
/// for exactly one target format, so this decision and the pipeline choice must never be made
/// separately — that mismatch aborted the first frame with the panel open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FinalTarget {
    /// The sRGB surface, the M4 path.
    Surface,
    /// `COMPOSED`, read by the overlay pass afterwards.
    Composed,
}

impl FinalTarget {
    /// The target for a frame, given whether the panel is shown.
    fn for_overlay(overlay: bool) -> Self {
        if overlay {
            Self::Composed
        } else {
            Self::Surface
        }
    }

    /// The resource the last image pass writes.
    fn resource(self) -> ResourceId {
        match self {
            Self::Surface => SURFACE,
            Self::Composed => COMPOSED,
        }
    }

    /// The colour format of that resource, which the pipeline must be built for.
    fn color_format(self, surface_format: wgpu::TextureFormat) -> wgpu::TextureFormat {
        match self {
            Self::Surface => surface_format,
            Self::Composed => HDR_FORMAT,
        }
    }
}

/// The surface, imported into the graph rather than allocated by it.
const SURFACE: ResourceId = ResourceId("surface");

/// The shadow map, kept between frames because its size never follows the window.
const SHADOW_MAP: ResourceId = ResourceId("shadow");

/// The scene's linear colour target, at render resolution.
const HDR: ResourceId = ResourceId("hdr");

/// The scene's depth buffer, at render resolution.
const DEPTH: ResourceId = ResourceId("depth");

/// The per-pixel displacement between this frame and the last, at render resolution.
const MOTION: ResourceId = ResourceId("motion");

/// The upscaled linear colour that the tone map reads.
const UPSCALED: ResourceId = ResourceId("upscaled");

/// Linear colour after tone mapping, before the optional diagnostics overlay.
///
/// The final pass writes here when the panel is shown, so the overlay samples linear colour and
/// the sRGB surface still receives exactly one hardware encode and one dither.
const COMPOSED: ResourceId = ResourceId("composed");

/// One thing to draw this frame, extracted from the scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawItem {
    /// Identity that stays the same while the object lives, so the renderer can carry its
    /// previous transform into the motion pass. It is not an ECS handle.
    pub id: u64,
    /// Geometry to draw.
    pub mesh: MeshId,
    /// Material to draw it with.
    pub material: MaterialId,
    /// World transform of the object.
    pub transform: Mat4,
    /// Draw layer; higher layers are drawn later and cover lower ones.
    pub layer: i16,
}

/// One instance draw: identical mesh, material and layer in a single call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DrawBatch {
    /// Geometry shared by every instance.
    pub mesh: MeshId,
    /// Material shared by every instance.
    pub material: MaterialId,
    /// Draw layer, preserved from the extracted items.
    pub layer: i16,
    /// Index of the first item in [`FrameData::items`].
    pub first: u32,
    /// Number of consecutive items drawn by this call.
    pub instance_count: u32,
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
    /// Near plane of the camera, used to linearize depth in the debug view.
    pub near: f32,
    /// Far plane of the camera, used to linearize depth in the debug view.
    pub far: f32,
    /// Objects to draw, in layer order; batch indices refer to this slice.
    pub items: &'a [DrawItem],
    /// Instance draws over `items`, also in layer order.
    pub batches: Vec<DrawBatch>,
    /// Lights that reach the frame.
    pub lights: Lights<'a>,
}

impl<'a> FrameData<'a> {
    /// A frame with one batch per item, for callers below the public facade.
    pub fn new(
        view_projection: Mat4,
        camera_position: Vec3,
        near: f32,
        far: f32,
        items: &'a [DrawItem],
        lights: Lights<'a>,
    ) -> Self {
        let batches = items
            .iter()
            .enumerate()
            .map(|(index, item)| DrawBatch {
                mesh: item.mesh,
                material: item.material,
                layer: item.layer,
                first: index as u32,
                instance_count: 1,
            })
            .collect();
        Self {
            view_projection,
            camera_position,
            near,
            far,
            items,
            batches,
            lights,
        }
    }
}

/// What happened to a frame the renderer was asked to draw.
///
/// The caller needs this to time its own loop: an interval measured across a frame that never
/// reached the display is the cost of asking for a frame, not the cost of a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameOutcome {
    /// The frame was drawn, submitted and presented.
    Presented,
    /// The surface handed out no image, so nothing was drawn and nothing was presented.
    Skipped,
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
    /// A shader module failed to compile instead of reaching a frame.
    Shader {
        /// Which built-in shader failed.
        label: &'static str,
        /// The compiler output to quote.
        detail: String,
    },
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
            Self::Shader { label, detail } => {
                formatter.write_str(&format_shader_error(label, detail))
            }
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
    /// The render graph could not be ordered.
    Graph(GraphError),
    /// A texture is larger than the device can allocate.
    TextureTooLarge {
        /// Which material slot carried it.
        label: &'static str,
        /// Requested width in pixels.
        width: u32,
        /// Requested height in pixels.
        height: u32,
        /// The device's limit on either dimension.
        limit: u32,
    },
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
            Self::Graph(error) => write!(formatter, "{error}"),
            Self::TextureTooLarge {
                label,
                width,
                height,
                limit,
            } => write!(
                formatter,
                "the {label} texture is {width} by {height} pixels, but this device allows at \
                 most {limit} in either dimension.\n\
                 The GPU cannot allocate a texture that large, so the upload was stopped before \
                 a validation error could abort the process.\n\
                 What to do: downscale the image in the model and load it again."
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
    /// Fraction of the output resolution the scene renders at; 1.0 means no reduction.
    scale: f32,
    /// Size of the scene targets, after `scale` and rounding.
    render_size: (u32, u32),
    /// Side length of the directional shadow map, in texels.
    shadow_size: u32,
    scene_pipeline: wgpu::RenderPipeline,
    shadow_pipeline: wgpu::RenderPipeline,
    upscale_pipeline: wgpu::RenderPipeline,
    tonemap_pipeline: wgpu::RenderPipeline,
    /// The same tone map built for `COMPOSED`, used while the panel is open.
    tonemap_hdr_pipeline: wgpu::RenderPipeline,
    motion_pipeline: wgpu::RenderPipeline,
    motion_debug_pipeline: wgpu::RenderPipeline,
    /// The same motion debug view built for `COMPOSED`.
    motion_debug_hdr_pipeline: wgpu::RenderPipeline,
    depth_debug_pipeline: wgpu::RenderPipeline,
    /// The same depth debug view built for `COMPOSED`.
    depth_debug_hdr_pipeline: wgpu::RenderPipeline,
    overlay_pipeline: wgpu::RenderPipeline,
    object_layout: wgpu::BindGroupLayout,
    texture_layout: wgpu::BindGroupLayout,
    post_layout: wgpu::BindGroupLayout,
    depth_layout: wgpu::BindGroupLayout,
    overlay_layout: wgpu::BindGroupLayout,
    shadow_layout: wgpu::BindGroupLayout,
    shadow_bind_group: wgpu::BindGroup,
    frame_buffer: wgpu::Buffer,
    frame_bind_group: wgpu::BindGroup,
    batch_buffer: wgpu::Buffer,
    batch_bind_group: wgpu::BindGroup,
    batch_capacity: u32,
    batch_stride: u32,
    instance_buffer: wgpu::Buffer,
    instance_capacity: u32,
    shadow_map: ShadowMap,
    pool: TransientPool,
    sampler: wgpu::Sampler,
    post_buffer: wgpu::Buffer,
    meshes: HashMap<MeshId, GpuMesh>,
    materials: HashMap<MaterialId, GpuMaterial>,
    /// Previous model matrix per object, with the frame it was last seen in.
    history: HashMap<u64, (u64, Mat4)>,
    /// Index of the frame being drawn; only successful frames advance it.
    frame_index: u64,
    /// The view-projection of the last drawn frame, before jitter.
    previous_view_projection: Option<Mat4>,
    /// Which Halton sample the scene uses this frame.
    jitter_index: u32,
    /// The diagnostic view selected by `THERMIK_DEBUG`.
    debug: DebugView,
    /// Per-pass durations, from GPU timestamps or from CPU encode time.
    timer: PassTimer,
    /// Font and quads, created only when the panel is actually shown.
    overlay_resources: Option<OverlayResources>,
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

        // Encoder-level timestamp writes need both features. An adapter that only advertises
        // TIMESTAMP_QUERY cannot write a query at all, so asking for it alone would fail on the
        // first frame without buying a single measurement.
        let timestamp_features =
            wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
        let gpu_timestamps = adapter.features().contains(timestamp_features);
        let required_features = if gpu_timestamps {
            timestamp_features
        } else {
            wgpu::Features::empty()
        };
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("thermik"),
                required_features,
                required_limits: wgpu::Limits::default(),
                experimental_features: wgpu::ExperimentalFeatures::disabled(),
                memory_hints: wgpu::MemoryHints::default(),
                trace: wgpu::Trace::Off,
            })
            .await
            .map_err(RendererError::Device)?;

        let (width, height) = (width.max(1), height.max(1));
        let scale = configured_scale();
        let render_size = scaled_size(width, height, scale);
        let debug = configured_debug();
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
        let object_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("thermik instance"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // The per-instance matrices stay in a storage buffer: one draw call reads all
                // of them with `instance_index`, keyed by the entity id that owns each history.
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let texture_layout = texture_layout(&device);
        let shadow_layout = shadow_layout(&device);
        let post_layout = post_layout(&device);
        let depth_layout = depth_layout(&device);
        let overlay_layout = overlay_layout(&device);

        let scene_shader = shader_module(&device, "thermik scene shader", SCENE_SHADER).await?;
        let post_shader = shader_module(&device, "thermik post shader", POST_SHADER).await?;
        let motion_shader = shader_module(&device, "thermik motion shader", MOTION_SHADER).await?;

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("thermik"),
            bind_group_layouts: &[
                Some(&frame_layout),
                Some(&object_layout),
                Some(&texture_layout),
                Some(&shadow_layout),
            ],
            immediate_size: 0,
        });

        let scene_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("thermik main"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &scene_shader,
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
                module: &scene_shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: HDR_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        // The shadow pass draws depth only: no colour target, no fragment stage. Its bind group
        // layout stops at the object uniforms, so it cannot sample a material by accident.
        let shadow_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("thermik shadow"),
                bind_group_layouts: &[Some(&frame_layout), Some(&object_layout)],
                immediate_size: 0,
            });
        let shadow_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("thermik shadow"),
            layout: Some(&shadow_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &scene_shader,
                entry_point: Some("vs_shadow"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(VERTEX_LAYOUT)],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState {
                    constant: SHADOW_DEPTH_BIAS,
                    slope_scale: SHADOW_SLOPE_BIAS,
                    clamp: 0.0,
                },
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: None,
            multiview_mask: None,
            cache: None,
        });

        let post_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("thermik post"),
            bind_group_layouts: &[Some(&post_layout)],
            immediate_size: 0,
        });
        let depth_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("thermik depth debug"),
                bind_group_layouts: &[Some(&depth_layout)],
                immediate_size: 0,
            });
        let fullscreen = |label: &'static str,
                          fragment: &'static str,
                          target: wgpu::TextureFormat,
                          layout: &wgpu::PipelineLayout| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: &post_shader,
                    entry_point: Some("vs_fullscreen"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &post_shader,
                    entry_point: Some(fragment),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: target,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let upscale_pipeline = fullscreen(
            "thermik upscale",
            "fs_upscale",
            HDR_FORMAT,
            &post_pipeline_layout,
        );
        // Each final pass exists twice, once per target format: the panel writes `COMPOSED` in
        // HDR and the closed panel writes the surface, and one pipeline cannot serve both.
        let surface_target = FinalTarget::Surface.color_format(format);
        let hdr_target = FinalTarget::Composed.color_format(format);
        let tonemap_pipeline = fullscreen(
            "thermik tonemap",
            "fs_tonemap",
            surface_target,
            &post_pipeline_layout,
        );
        let tonemap_hdr_pipeline = fullscreen(
            "thermik tonemap hdr",
            "fs_tonemap",
            hdr_target,
            &post_pipeline_layout,
        );
        let motion_debug_pipeline = fullscreen(
            "thermik motion debug",
            "fs_debug_motion",
            surface_target,
            &post_pipeline_layout,
        );
        let motion_debug_hdr_pipeline = fullscreen(
            "thermik motion debug hdr",
            "fs_debug_motion",
            hdr_target,
            &post_pipeline_layout,
        );
        let depth_debug_pipeline = fullscreen(
            "thermik depth debug",
            "fs_debug_depth",
            surface_target,
            &depth_pipeline_layout,
        );
        let depth_debug_hdr_pipeline = fullscreen(
            "thermik depth debug hdr",
            "fs_debug_depth",
            hdr_target,
            &depth_pipeline_layout,
        );

        let overlay_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("thermik overlay"),
                bind_group_layouts: &[Some(&overlay_layout)],
                immediate_size: 0,
            });
        let overlay_shader =
            shader_module(&device, "thermik overlay shader", OVERLAY_SHADER).await?;
        let overlay_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("thermik overlay"),
            layout: Some(&overlay_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &overlay_shader,
                entry_point: Some("vs_quad"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(crate::overlay::VERTEX_LAYOUT)],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &overlay_shader,
                entry_point: Some("fs_quad"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::SrcAlpha,
                            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                            operation: wgpu::BlendOperation::Add,
                        },
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        // The motion pass redraws the geometry with its own vertex stage and tests against the
        // depth the scene pass wrote. It does not write depth: the scene's depth is the truth.
        let motion_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("thermik motion"),
                bind_group_layouts: &[Some(&frame_layout), Some(&object_layout)],
                immediate_size: 0,
            });
        let motion_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("thermik motion"),
            layout: Some(&motion_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &motion_shader,
                entry_point: Some("vs_motion"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(VERTEX_LAYOUT)],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &motion_shader,
                entry_point: Some("fs_motion"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: MOTION_FORMAT,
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

        // One slot of each kind is enough for an empty frame and avoids zero-sized buffers.
        let batch_capacity = 1;
        let batch_stride = align_up(
            size_of::<BatchUniforms>() as u32,
            device.limits().min_uniform_buffer_offset_alignment,
        );
        let batch_buffer = batch_buffer(&device, batch_stride, batch_capacity);
        let instance_capacity = 1;
        let instance_buffer = instance_buffer(&device, instance_capacity);
        let batch_bind_group =
            batch_bind_group(&device, &object_layout, &batch_buffer, &instance_buffer);

        let post_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("thermik post uniforms"),
            size: size_of::<PostUniforms>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let shadow_map = ShadowMap::new(&device, SHADOW_MAP_SIZE);
        let shadow_bind_group = shadow_bind_group(&device, &shadow_layout, &shadow_map.view);

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("thermik post sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let factory_window = window.clone();
        let surface_factory = Box::new(
            move |instance: &wgpu::Instance| -> Result<
                wgpu::Surface<'static>,
                wgpu::CreateSurfaceError,
            > { instance.create_surface(factory_window.clone()) },
        );

        let timer = PassTimer::new(&device, &queue, gpu_timestamps);
        Ok(Self {
            instance,
            surface,
            surface_factory,
            device,
            queue,
            config,
            scale,
            render_size,
            shadow_size: SHADOW_MAP_SIZE,
            debug,
            scene_pipeline,
            shadow_pipeline,
            upscale_pipeline,
            tonemap_pipeline,
            tonemap_hdr_pipeline,
            motion_pipeline,
            motion_debug_pipeline,
            motion_debug_hdr_pipeline,
            depth_debug_pipeline,
            depth_debug_hdr_pipeline,
            overlay_pipeline,
            object_layout,
            texture_layout,
            post_layout,
            depth_layout,
            overlay_layout,
            shadow_layout,
            shadow_bind_group,
            frame_buffer,
            frame_bind_group,
            batch_buffer,
            batch_bind_group,
            batch_capacity,
            batch_stride,
            instance_buffer,
            instance_capacity,
            shadow_map,
            pool: TransientPool::new(),
            sampler,
            post_buffer,
            meshes: HashMap::new(),
            materials: HashMap::new(),
            history: HashMap::new(),
            frame_index: 0,
            previous_view_projection: None,
            jitter_index: 0,
            timer,
            overlay_resources: None,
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

    /// Rebuilds the surface for a new window size.
    ///
    /// A zero size means the window is minimised: the surface cannot be configured with it, and
    /// the next frame is skipped until it comes back.
    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.render_size = scaled_size(width, height, self.scale);
        self.surface.configure(&self.device, &self.config);
        // The old history belongs to a different frame size: reprojecting into it would produce
        // vectors with no relation to the pixels they land on.
        self.reset_history();
    }

    /// Changes the render scale without reconfiguring the surface.
    ///
    /// Transient targets are pooled by size, so switching between the discrete quality scales
    /// reuses textures instead of allocating them every frame.
    pub fn set_scale(&mut self, scale: f32) {
        if !scale.is_finite() || scale <= 0.0 {
            return;
        }
        let scale = scale.clamp(0.1, 2.0);
        if (self.scale - scale).abs() < 1e-6 {
            return;
        }
        self.scale = scale;
        self.render_size = scaled_size(self.config.width, self.config.height, scale);
        self.reset_history();
    }

    /// Resizes the directional shadow map to the automatic budget.
    pub fn set_shadow_size(&mut self, size: u32) {
        let size = size.clamp(256, 4096);
        if self.shadow_size == size {
            return;
        }
        self.shadow_size = size;
        self.shadow_map = ShadowMap::new(&self.device, size);
        self.shadow_bind_group =
            shadow_bind_group(&self.device, &self.shadow_layout, &self.shadow_map.view);
    }

    /// Current render scale.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Current shadow-map side length, in texels.
    pub fn shadow_size(&self) -> u32 {
        self.shadow_size
    }

    fn reset_history(&mut self) {
        self.history.clear();
        self.previous_view_projection = None;
        self.frame_index = 0;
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
                bounds: mesh.bounds,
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
    ) -> Result<(), RenderError> {
        // Check before the upload: wgpu reports an oversized texture at submit time, which is a
        // validation panic rather than a value the caller can show.
        let limit = self.device.limits().max_texture_dimension_2d;
        if let Some(data) = base_color {
            check_texture("base colour", data, limit)?;
        }
        if let Some(data) = metallic_roughness {
            check_texture("metallic-roughness", data, limit)?;
        }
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
        Ok(())
    }

    /// Draws and presents one frame, recording pass timings into `stats`.
    ///
    /// `overlay` carries the panel text; `None` keeps the graph exactly as it was in M4. The
    /// outcome says whether the frame reached the display, so a caller that times the loop can
    /// leave out the frames that were only attempted.
    pub fn render(
        &mut self,
        frame: &FrameData<'_>,
        stats: &mut FrameStats,
        overlay: Option<&[String]>,
    ) -> Result<FrameOutcome, RenderError> {
        if self.config.width == 0 || self.config.height == 0 {
            return Ok(FrameOutcome::Skipped);
        }
        self.timer.begin_frame(stats);

        self.ensure_batch_capacity(frame.batches.len());
        self.ensure_instance_capacity(frame.items.len());

        // The shadow camera is fitted to what is drawn this frame, so it follows the scene
        // instead of a guessed box.
        let light_space = frame.lights.sun.map(|sun| {
            fit_light_space(
                scene_bounds(frame.items, &self.meshes),
                sun.direction,
                self.shadow_size,
            )
        });

        // The scene draws through the jittered matrix; motion reprojects through the plain one,
        // so the sub-pixel shift can never be mistaken for movement.
        let size = Vec2::new(self.render_size.0 as f32, self.render_size.1 as f32);
        let projection = jitter::projection(frame.view_projection, self.jitter_index, size);
        // An object seen for the first time, or one that skipped a frame, has no usable previous
        // transform: its previous state is its current one, which yields a zero vector.
        let previous_view_projection = self.previous_view_projection.unwrap_or(projection.motion);
        self.queue.write_buffer(
            &self.frame_buffer,
            0,
            bytemuck::bytes_of(&frame_uniforms(
                frame,
                light_space.as_ref(),
                projection.scene,
                projection.motion,
                previous_view_projection,
            )),
        );
        // Material factors are per batch; matrices are per item, including each instance's
        // previous model. The entity id is only a history key, never a batching key.
        for (index, batch) in frame.batches.iter().enumerate() {
            let material = self
                .materials
                .get(&batch.material)
                .ok_or(RenderError::MissingMaterial(batch.material))?;
            let uniforms = BatchUniforms {
                base_color: material.base_color,
                factors: [material.metallic, material.roughness, 0.0, 0.0],
                first_instance: [batch.first, 0, 0, 0],
            };
            let offset = index as u64 * u64::from(self.batch_stride);
            self.queue
                .write_buffer(&self.batch_buffer, offset, bytemuck::bytes_of(&uniforms));
        }
        for (index, item) in frame.items.iter().enumerate() {
            let previous_model = match self.history.get(&item.id) {
                Some((seen, model)) if *seen + 1 == self.frame_index => *model,
                _ => item.transform,
            };
            let instance = InstanceData {
                model: item.transform.to_cols_array_2d(),
                normal: normal_matrix_uniform(item.transform),
                previous_model: previous_model.to_cols_array_2d(),
            };
            let offset = index as u64 * instance_stride();
            self.queue
                .write_buffer(&self.instance_buffer, offset, bytemuck::bytes_of(&instance));
        }

        let frame_texture = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&self.device, &self.config);
                return Ok(FrameOutcome::Skipped);
            }
            // Nothing to show: the frame is dropped rather than drawn into a hidden surface.
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                return Ok(FrameOutcome::Skipped);
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                // macOS drops the drawable when the display or its resolution changes; a fresh
                // surface on the same window is enough to recover.
                let surface =
                    (self.surface_factory)(&self.instance).map_err(RenderError::Surface)?;
                self.surface = surface;
                self.surface.configure(&self.device, &self.config);
                return Ok(FrameOutcome::Skipped);
            }
            wgpu::CurrentSurfaceTexture::Validation => return Err(RenderError::Validation),
        };

        let surface_view = frame_texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let graph = frame_graph(self.debug, overlay.is_some(), light_space.is_some());
        let descs = transient_descs(
            self.render_size,
            (self.config.width, self.config.height),
            overlay.is_some(),
        );
        let ordered = graph
            .order(&[SURFACE, SHADOW_MAP], &descs)
            .map_err(RenderError::Graph)?;

        self.pool.begin_frame();
        let mut views: HashMap<ResourceId, wgpu::TextureView> = HashMap::new();
        for (resource, desc) in &descs {
            let view = self.pool.acquire(&self.device, *desc);
            views.insert(*resource, view);
        }
        views.insert(SURFACE, surface_view);
        views.insert(SHADOW_MAP, self.shadow_map.view.clone());

        self.queue.write_buffer(
            &self.post_buffer,
            0,
            bytemuck::bytes_of(&post_uniforms(
                self.config.width,
                self.config.height,
                frame.near,
                frame.far,
            )),
        );
        let upscale_bind = post_bind_group(
            &self.device,
            &self.post_layout,
            &self.post_buffer,
            &views[&HDR],
            &self.sampler,
        );
        let tonemap_bind = post_bind_group(
            &self.device,
            &self.post_layout,
            &self.post_buffer,
            &views[&UPSCALED],
            &self.sampler,
        );
        let motion_debug_bind = post_bind_group(
            &self.device,
            &self.post_layout,
            &self.post_buffer,
            &views[&MOTION],
            &self.sampler,
        );
        let depth_debug_bind = depth_bind_group(
            &self.device,
            &self.depth_layout,
            &self.post_buffer,
            &views[&DEPTH],
        );
        let final_target = FinalTarget::for_overlay(overlay.is_some());
        let overlay_bind = if overlay.is_some() {
            if self.overlay_resources.is_none() {
                self.overlay_resources = Some(OverlayResources::new(&self.device, &self.queue));
            }
            let atlas_view = self
                .overlay_resources
                .as_ref()
                .expect("overlay resources were just created")
                .atlas_view();
            Some(overlay_bind_group(
                &self.device,
                &self.overlay_layout,
                &self.post_buffer,
                &views[&COMPOSED],
                atlas_view,
                &self.sampler,
            ))
        } else {
            None
        };

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("thermik frame"),
            });

        let mut draw_call_count = 0usize;
        for index in ordered {
            let pass = graph.pass(index);
            self.timer.begin_pass(pass.name, &mut encoder);
            match pass.kind {
                PassKind::Shadow => {
                    self.encode_shadow(&mut encoder, frame);
                    draw_call_count += frame.batches.len();
                }
                PassKind::Scene => {
                    self.encode_scene(&mut encoder, &views[&HDR], &views[&DEPTH], frame);
                    draw_call_count += frame.batches.len();
                }
                PassKind::Motion => {
                    self.encode_motion(&mut encoder, &views[&MOTION], &views[&DEPTH], frame);
                    draw_call_count += frame.batches.len();
                }
                PassKind::Upscale => {
                    self.encode_fullscreen(
                        &mut encoder,
                        "thermik upscale",
                        &self.upscale_pipeline,
                        &views[&UPSCALED],
                        &upscale_bind,
                    );
                    draw_call_count += 1;
                }
                PassKind::Tonemap => {
                    // The pipeline is chosen by the same value that chose the target: a pipeline
                    // built for the surface cannot draw into `Rgba16Float` and vice versa.
                    let pipeline = match final_target {
                        FinalTarget::Surface => &self.tonemap_pipeline,
                        FinalTarget::Composed => &self.tonemap_hdr_pipeline,
                    };
                    self.encode_fullscreen(
                        &mut encoder,
                        "thermik tonemap",
                        pipeline,
                        &views[&final_target.resource()],
                        &tonemap_bind,
                    );
                    draw_call_count += 1;
                }
                PassKind::DebugMotion => {
                    let pipeline = match final_target {
                        FinalTarget::Surface => &self.motion_debug_pipeline,
                        FinalTarget::Composed => &self.motion_debug_hdr_pipeline,
                    };
                    self.encode_fullscreen(
                        &mut encoder,
                        "thermik motion debug",
                        pipeline,
                        &views[&final_target.resource()],
                        &motion_debug_bind,
                    );
                    draw_call_count += 1;
                }
                PassKind::DebugDepth => {
                    let pipeline = match final_target {
                        FinalTarget::Surface => &self.depth_debug_pipeline,
                        FinalTarget::Composed => &self.depth_debug_hdr_pipeline,
                    };
                    self.encode_fullscreen(
                        &mut encoder,
                        "thermik depth debug",
                        pipeline,
                        &views[&final_target.resource()],
                        &depth_debug_bind,
                    );
                    draw_call_count += 1;
                }
                PassKind::Overlay => {
                    let lines = overlay.expect("the overlay pass only exists with text");
                    let resources = self
                        .overlay_resources
                        .as_ref()
                        .expect("overlay resources were created");
                    resources.encode(
                        &mut encoder,
                        crate::overlay::OverlayDraw {
                            pipeline: &self.overlay_pipeline,
                            queue: &self.queue,
                            target: &views[&SURFACE],
                            lines,
                            output_size: (self.config.width, self.config.height),
                            bind_group: overlay_bind.as_ref().expect("overlay bind group exists"),
                        },
                    );
                    draw_call_count += 1;
                }
            }
            self.timer.end_pass(stats, &mut encoder);
        }
        self.timer.finish(&mut encoder);
        self.queue.submit(Some(encoder.finish()));
        self.timer.after_submit(&self.device);
        self.queue.present(frame_texture);

        let triangle_count = frame
            .items
            .iter()
            .filter_map(|item| self.meshes.get(&item.mesh))
            .map(|mesh| mesh.index_count as usize / 3)
            .sum();
        {
            let counts = stats.counts_mut();
            counts.draw_call_count = draw_call_count;
            counts.object_count = frame.items.len();
            counts.triangle_count = triangle_count;
            counts.point_light_count = frame.lights.points.len().min(MAX_POINT_LIGHTS);
            counts.frame_scale = self.scale;
            counts.render_width = self.render_size.0;
            counts.render_height = self.render_size.1;
            counts.output_width = self.config.width;
            counts.output_height = self.config.height;
        }

        for item in frame.items {
            self.history
                .insert(item.id, (self.frame_index, item.transform));
        }
        self.previous_view_projection = Some(projection.motion);
        self.frame_index += 1;
        self.jitter_index = (self.jitter_index + 1) % JITTER_SAMPLES;
        Ok(FrameOutcome::Presented)
    }

    fn encode_shadow(&self, encoder: &mut wgpu::CommandEncoder, frame: &FrameData<'_>) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("thermik shadow pass"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.shadow_map.view,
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

        pass.set_pipeline(&self.shadow_pipeline);
        pass.set_bind_group(0, &self.frame_bind_group, &[]);
        for (index, batch) in frame.batches.iter().enumerate() {
            let Some(mesh) = self.meshes.get(&batch.mesh) else {
                continue;
            };
            let offset = index as u32 * self.batch_stride;
            pass.set_bind_group(1, &self.batch_bind_group, &[offset]);
            pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
            pass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..mesh.index_count, 0, 0..batch.instance_count);
        }
    }

    fn encode_scene(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        color: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        frame: &FrameData<'_>,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("thermik main pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    // Transparent black: alpha zero means "nothing drawn here", which the tone
                    // map turns into the background.
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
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

        pass.set_pipeline(&self.scene_pipeline);
        pass.set_bind_group(0, &self.frame_bind_group, &[]);
        pass.set_bind_group(3, &self.shadow_bind_group, &[]);
        for (index, batch) in frame.batches.iter().enumerate() {
            let (Some(mesh), Some(material)) = (
                self.meshes.get(&batch.mesh),
                self.materials.get(&batch.material),
            ) else {
                continue;
            };
            let offset = index as u32 * self.batch_stride;
            pass.set_bind_group(1, &self.batch_bind_group, &[offset]);
            pass.set_bind_group(2, &material.bind_group, &[]);
            pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
            pass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..mesh.index_count, 0, 0..batch.instance_count);
        }
    }

    fn encode_motion(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        color: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        frame: &FrameData<'_>,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("thermik motion pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    // Zero means "no motion": pixels no object covers stay at zero.
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                // Read-only: the scene's depth decides which fragment is visible, and the
                // motion pass must not change it.
                view: depth,
                depth_ops: None,
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });

        pass.set_pipeline(&self.motion_pipeline);
        pass.set_bind_group(0, &self.frame_bind_group, &[]);
        for (index, batch) in frame.batches.iter().enumerate() {
            let Some(mesh) = self.meshes.get(&batch.mesh) else {
                continue;
            };
            let offset = index as u32 * self.batch_stride;
            pass.set_bind_group(1, &self.batch_bind_group, &[offset]);
            pass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
            pass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..mesh.index_count, 0, 0..batch.instance_count);
        }
    }

    fn encode_fullscreen(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        label: &str,
        pipeline: &wgpu::RenderPipeline,
        target: &wgpu::TextureView,
        bind_group: &wgpu::BindGroup,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, bind_group, &[]);
        pass.draw(0..3, 0..1);
    }

    fn ensure_batch_capacity(&mut self, count: usize) {
        let needed = count.max(1) as u32;
        if needed <= self.batch_capacity {
            return;
        }
        self.batch_capacity = needed;
        self.batch_buffer = batch_buffer(&self.device, self.batch_stride, needed);
        self.batch_bind_group = batch_bind_group(
            &self.device,
            &self.object_layout,
            &self.batch_buffer,
            &self.instance_buffer,
        );
    }

    fn ensure_instance_capacity(&mut self, count: usize) {
        let needed = count.max(1) as u32;
        if needed <= self.instance_capacity {
            return;
        }
        self.instance_capacity = needed;
        self.instance_buffer = instance_buffer(&self.device, needed);
        self.batch_bind_group = batch_bind_group(
            &self.device,
            &self.object_layout,
            &self.batch_buffer,
            &self.instance_buffer,
        );
    }
}

/// Finds the first line number in a shader compiler message.
fn shader_error_line(detail: &str) -> Option<u32> {
    let parse_after = |marker: &str| -> Option<u32> {
        let start = detail.find(marker)? + marker.len();
        let digits: String = detail[start..]
            .chars()
            .skip_while(|ch| !ch.is_ascii_digit())
            .take_while(|ch| ch.is_ascii_digit())
            .collect();
        digits.parse().ok()
    };
    parse_after("wgsl:").or_else(|| parse_after("line").or_else(|| parse_after(":")))
}

/// Turns a WGSL compiler message into an error that answers what, why and what to do.
///
/// The line is taken from the compiler output, not guessed: when the output has no line, the
/// message says so instead of inventing one.
pub fn format_shader_error(label: &str, detail: &str) -> String {
    match shader_error_line(detail) {
        Some(line) => format!(
            "the shader `{label}` failed to compile at line {line}: {detail}.\n\
             The WGSL compiler rejected that line, so no pipeline could be built.\n\
             What to do: fix line {line} of the shader and restart the application."
        ),
        None => format!(
            "the shader `{label}` failed to compile: {detail}.\n\
             The WGSL compiler rejected the source, but its output has no line number.\n\
             What to do: read the compiler output above and fix the reported source."
        ),
    }
}

/// Whether an image fits the device's 2D texture limit.
///
/// Checking before upload turns a driver validation panic into a value the caller can report.
pub fn texture_dimensions_fit(width: u32, height: u32, max_dimension: u32) -> bool {
    width > 0 && height > 0 && width <= max_dimension && height <= max_dimension
}

/// The graph of one frame, in both its plain and its overlay form.
///
/// Building it in a pure function lets the input and output declarations be checked without a
/// device: a pass that reads a target nobody writes fails the same way in a test as in a frame.
fn frame_graph(debug: DebugView, overlay: bool, has_sun: bool) -> RenderGraph {
    let mut graph = RenderGraph::new();
    if has_sun {
        graph.add(PassDesc {
            name: "shadow",
            kind: PassKind::Shadow,
            reads: &[],
            writes: &[SHADOW_MAP],
        });
    }
    graph.add(PassDesc {
        name: "scene",
        kind: PassKind::Scene,
        reads: &[SHADOW_MAP],
        writes: &[HDR, DEPTH],
    });
    // The final pass writes COMPOSED when the panel is shown, so the overlay can sample linear
    // colour and the surface still receives exactly one hardware encode and one dither.
    let final_target: &'static [ResourceId] = if overlay { &[COMPOSED] } else { &[SURFACE] };
    match debug {
        DebugView::Off => {
            graph.add(PassDesc {
                name: "motion",
                kind: PassKind::Motion,
                reads: &[DEPTH],
                writes: &[MOTION],
            });
            // The upscale placeholder sits here, before tone mapping: this is the point where
            // the real upscaler of M7 goes, and it does not need the scene pass to change.
            graph.add(PassDesc {
                name: "upscale",
                kind: PassKind::Upscale,
                reads: &[HDR],
                writes: &[UPSCALED],
            });
            graph.add(PassDesc {
                name: "tonemap",
                kind: PassKind::Tonemap,
                reads: &[UPSCALED],
                writes: final_target,
            });
        }
        DebugView::Motion => {
            graph.add(PassDesc {
                name: "motion",
                kind: PassKind::Motion,
                reads: &[DEPTH],
                writes: &[MOTION],
            });
            graph.add(PassDesc {
                name: "motion debug",
                kind: PassKind::DebugMotion,
                reads: &[MOTION],
                writes: final_target,
            });
        }
        DebugView::Depth => {
            graph.add(PassDesc {
                name: "depth debug",
                kind: PassKind::DebugDepth,
                reads: &[DEPTH],
                writes: final_target,
            });
        }
    }
    if overlay {
        graph.add(PassDesc {
            name: "overlay",
            kind: PassKind::Overlay,
            reads: &[COMPOSED],
            writes: &[SURFACE],
        });
    }
    graph
}

/// The transient targets of one frame: scene targets at render size, the upscale at output size.
fn transient_descs(
    render_size: (u32, u32),
    output_size: (u32, u32),
    overlay: bool,
) -> HashMap<ResourceId, TextureDesc> {
    let (render_width, render_height) = render_size;
    let scene_color = TextureDesc {
        width: render_width,
        height: render_height,
        format: HDR_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
    };
    let mut descs = HashMap::new();
    descs.insert(HDR, scene_color);
    descs.insert(
        MOTION,
        TextureDesc {
            width: render_width,
            height: render_height,
            format: MOTION_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        },
    );
    descs.insert(
        DEPTH,
        TextureDesc {
            width: render_width,
            height: render_height,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        },
    );
    descs.insert(
        UPSCALED,
        TextureDesc {
            width: output_size.0,
            height: output_size.1,
            format: HDR_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        },
    );
    if overlay {
        descs.insert(
            COMPOSED,
            TextureDesc {
                width: output_size.0,
                height: output_size.1,
                format: HDR_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
            },
        );
    }
    descs
}

/// The render scale from `THERMIK_SCALE`, clamped to a range where the frame still makes sense.
fn configured_scale() -> f32 {
    std::env::var("THERMIK_SCALE")
        .ok()
        .and_then(|value| value.parse::<f32>().ok())
        .filter(|value| value.is_finite() && *value > 0.0)
        .map(|value| value.clamp(0.1, 2.0))
        .unwrap_or(1.0)
}

/// The diagnostic view from `THERMIK_DEBUG`; anything unknown means no debug view.
fn configured_debug() -> DebugView {
    match std::env::var("THERMIK_DEBUG").ok().as_deref() {
        Some("motion") => DebugView::Motion,
        Some("depth") => DebugView::Depth,
        _ => DebugView::Off,
    }
}

/// The scene target size for an output size and a scale, rounded and never zero.
fn scaled_size(width: u32, height: u32, scale: f32) -> (u32, u32) {
    let scaled = |value: u32| ((value as f32 * scale).round() as u32).max(1);
    (scaled(width), scaled(height))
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

fn shadow_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("thermik shadow"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Depth,
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        }],
    })
}

fn shadow_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    view: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("thermik shadow"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::TextureView(view),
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

fn post_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("thermik post"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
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

fn depth_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("thermik depth debug"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
        ],
    })
}

/// Rejects an image larger than the device limit before a GPU allocation is attempted.
fn check_texture(label: &'static str, data: &TextureData, limit: u32) -> Result<(), RenderError> {
    if texture_dimensions_fit(data.width, data.height, limit) {
        return Ok(());
    }
    Err(RenderError::TextureTooLarge {
        label,
        width: data.width,
        height: data.height,
        limit,
    })
}

/// Creates a shader module inside an error scope so a bad WGSL file cannot abort the process.
async fn shader_module(
    device: &wgpu::Device,
    label: &'static str,
    source: &str,
) -> Result<wgpu::ShaderModule, RendererError> {
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    if let Some(error) = scope.pop().await {
        return Err(RendererError::Shader {
            label,
            detail: error.to_string(),
        });
    }
    Ok(module)
}

fn overlay_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let texture = |binding: u32| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("thermik overlay"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                // The vertex stage converts pixel coordinates with the output size.
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            texture(1),
            texture(2),
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    })
}

fn post_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    buffer: &wgpu::Buffer,
    view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("thermik post"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

fn overlay_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    buffer: &wgpu::Buffer,
    composed_view: &wgpu::TextureView,
    atlas_view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("thermik overlay"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(composed_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(atlas_view),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

fn depth_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    buffer: &wgpu::Buffer,
    view: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("thermik depth debug"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(view),
            },
        ],
    })
}

fn batch_buffer(device: &wgpu::Device, stride: u32, capacity: u32) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("thermik object uniforms"),
        size: stride as wgpu::BufferAddress * capacity as wgpu::BufferAddress,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn batch_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    batch_buffer: &wgpu::Buffer,
    instance_buffer: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("thermik instance data"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: batch_buffer,
                    offset: 0,
                    size: wgpu::BufferSize::new(size_of::<BatchUniforms>() as u64),
                }),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: instance_buffer.as_entire_binding(),
            },
        ],
    })
}

fn instance_buffer(device: &wgpu::Device, capacity: u32) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("thermik instance matrices"),
        size: instance_stride() * u64::from(capacity),
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn instance_stride() -> u64 {
    size_of::<InstanceData>() as u64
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
    motion_view_projection: [[f32; 4]; 4],
    previous_view_projection: [[f32; 4]; 4],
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

/// The uniforms the fullscreen passes read.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct PostUniforms {
    output_size: [f32; 2],
    exposure: f32,
    motion_gain: f32,
    near: f32,
    far: f32,
    _padding: [f32; 2],
    background: [f32; 4],
}

fn frame_uniforms(
    frame: &FrameData<'_>,
    light_space: Option<&LightSpace>,
    view_projection: Mat4,
    motion_view_projection: Mat4,
    previous_view_projection: Mat4,
) -> FrameUniforms {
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

    let (light_view_projection, shadow_texel, shadow_normal_offset) = match light_space {
        Some(space) => (
            space.view_projection.to_cols_array_2d(),
            space.texel_world,
            space.texel_world * SHADOW_NORMAL_OFFSET_TEXELS,
        ),
        None => (Mat4::IDENTITY.to_cols_array_2d(), 0.0, 0.0),
    };

    FrameUniforms {
        view_projection: view_projection.to_cols_array_2d(),
        motion_view_projection: motion_view_projection.to_cols_array_2d(),
        previous_view_projection: previous_view_projection.to_cols_array_2d(),
        light_view_projection,
        camera_position: frame.camera_position.extend(1.0).to_array(),
        exposure: EXPOSURE,
        ambient_strength: AMBIENT_STRENGTH,
        shadow_texel,
        shadow_normal_offset,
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

fn post_uniforms(width: u32, height: u32, near: f32, far: f32) -> PostUniforms {
    PostUniforms {
        output_size: [width as f32, height as f32],
        exposure: EXPOSURE,
        motion_gain: MOTION_DEBUG_GAIN,
        near,
        far,
        _padding: [0.0; 2],
        background: [BACKGROUND[0], BACKGROUND[1], BACKGROUND[2], 0.0],
    }
}

/// Material factors and the instance-buffer offset for one draw call.
///
/// The four-word index keeps the uniform struct 16-byte aligned for WGSL; only `.x` is used.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct BatchUniforms {
    base_color: [f32; 4],
    /// Metallic and roughness factors from the material; the last two are padding.
    factors: [f32; 4],
    first_instance: [u32; 4],
}

/// Matrices of one extracted object, read by the vertex stage through `instance_index`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct InstanceData {
    model: [[f32; 4]; 4],
    /// A 3 by 3 normal matrix stored as three 16-byte columns, as WGSL lays it out.
    normal: [[f32; 4]; 3],
    /// The model matrix of the previous frame, or the current one when the object is new.
    previous_model: [[f32; 4]; 4],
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
    /// Object-space bounds, used to fit the shadow map to what is actually drawn.
    bounds: Aabb,
}

/// The orthographic light camera and the world size of one shadow texel.
struct LightSpace {
    view_projection: Mat4,
    texel_world: f32,
}

/// Fits an orthographic camera to `bounds` as seen along `direction`.
///
/// The bounds come from the extracted objects, not from a constant: a fixed box either clips the
/// shadow of a large scene or spends most of the map on empty space.
fn fit_light_space(bounds: Aabb, direction: Vec3, shadow_size: u32) -> LightSpace {
    let center = (bounds.min + bounds.max) * 0.5;
    let radius = ((bounds.max - bounds.min) * 0.5).length().max(0.001);
    let direction = direction.try_normalize().unwrap_or(Vec3::NEG_Y);
    // Up must not be parallel to the view direction, or look_at degenerates.
    let up = if direction.y.abs() > 0.99 {
        Vec3::Z
    } else {
        Vec3::Y
    };
    let eye = center - direction * (radius * 2.0 + 0.01);
    let view = glam::camera::rh::view::look_at_mat4(eye, center, up);

    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    for index in 0..8 {
        let corner = Vec3::new(
            if index & 1 == 0 {
                bounds.min.x
            } else {
                bounds.max.x
            },
            if index & 2 == 0 {
                bounds.min.y
            } else {
                bounds.max.y
            },
            if index & 4 == 0 {
                bounds.min.z
            } else {
                bounds.max.z
            },
        );
        let light_space = view.transform_point3(corner);
        min = min.min(light_space);
        max = max.max(light_space);
    }

    // A square extent keeps one shadow texel the same size in both axes, so the normal offset
    // below is a single number.
    let half = ((max.x - min.x).max(max.y - min.y) * 0.5 * SHADOW_BOUNDS_PADDING).max(0.001);
    let center_x = (min.x + max.x) * 0.5;
    let center_y = (min.y + max.y) * 0.5;
    let near = (-max.z).max(0.01);
    let far = (-min.z).max(near + 0.01);
    let projection = glam::camera::rh::proj::directx::orthographic(
        center_x - half,
        center_x + half,
        center_y - half,
        center_y + half,
        near,
        far,
    );

    LightSpace {
        view_projection: projection * view,
        texel_world: 2.0 * half / shadow_size as f32,
    }
}

/// The world box around everything that will be drawn.
fn scene_bounds(items: &[DrawItem], meshes: &HashMap<MeshId, GpuMesh>) -> Aabb {
    let mut bounds = Aabb::EMPTY;
    for item in items {
        if let Some(mesh) = meshes.get(&item.mesh) {
            bounds = bounds.union(mesh.bounds.transformed(item.transform));
        }
    }
    if bounds.is_empty() {
        Aabb {
            min: Vec3::splat(-1.0),
            max: Vec3::splat(1.0),
        }
    } else {
        bounds
    }
}

struct GpuMaterial {
    base_color: [f32; 4],
    metallic: f32,
    roughness: f32,
    bind_group: wgpu::BindGroup,
}

/// The directional shadow map: one depth texture, drawn into by the shadow pass and sampled by
/// the main pass.
struct ShadowMap {
    /// Kept alive by the view in practice, but owning it states the dependency plainly.
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
}

impl ShadowMap {
    fn new(device: &wgpu::Device, size: u32) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("thermik shadow"),
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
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
    use glam::Vec4Swizzles;

    fn item(mesh: u32, layer: i16) -> DrawItem {
        DrawItem {
            id: u64::from(mesh),
            mesh: MeshId(mesh),
            material: MaterialId(0),
            transform: Mat4::IDENTITY,
            layer,
        }
    }

    #[test]
    fn a_frame_without_a_plan_has_one_batch_per_item() {
        let items = [item(1, 0), item(2, 0), item(3, 1)];
        let lights = Lights {
            sun: None,
            points: &[],
        };
        let frame = FrameData::new(Mat4::IDENTITY, Vec3::ZERO, 0.1, 100.0, &items, lights);

        assert_eq!(frame.batches.len(), 3);
        assert_eq!(frame.batches[0].first, 0);
        assert_eq!(frame.batches[0].instance_count, 1);
        assert_eq!(frame.batches[2].layer, 1);
    }

    #[test]
    fn instance_data_has_the_stride_the_shader_expects() {
        assert_eq!(size_of::<InstanceData>(), 176);
        assert_eq!(size_of::<BatchUniforms>(), 48);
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
    fn the_light_camera_contains_the_whole_scene_box() {
        let bounds = Aabb {
            min: Vec3::new(-2.0, 0.0, -3.0),
            max: Vec3::new(4.0, 5.0, 1.0),
        };
        let space = fit_light_space(bounds, Vec3::new(-0.4, -1.0, -0.3), SHADOW_MAP_SIZE);

        for index in 0..8 {
            let corner = Vec3::new(
                if index & 1 == 0 {
                    bounds.min.x
                } else {
                    bounds.max.x
                },
                if index & 2 == 0 {
                    bounds.min.y
                } else {
                    bounds.max.y
                },
                if index & 4 == 0 {
                    bounds.min.z
                } else {
                    bounds.max.z
                },
            );
            let clip = space.view_projection * corner.extend(1.0);
            let ndc = clip.truncate() / clip.w;
            assert!((-1.0..=1.0).contains(&ndc.x), "x out of range: {ndc:?}");
            assert!((-1.0..=1.0).contains(&ndc.y), "y out of range: {ndc:?}");
            assert!((0.0..=1.0).contains(&ndc.z), "z out of range: {ndc:?}");
        }
        assert!(space.texel_world > 0.0);
    }

    #[test]
    fn a_degenerate_box_still_produces_a_finite_light_camera() {
        let point = Vec3::new(1.0, 2.0, 3.0);
        let space = fit_light_space(
            Aabb {
                min: point,
                max: point,
            },
            Vec3::NEG_Y,
            SHADOW_MAP_SIZE,
        );
        assert!(space
            .view_projection
            .to_cols_array()
            .iter()
            .all(|value| value.is_finite()));
    }

    /// The CPU mirror of the motion shader, so the convention can be checked without a GPU.
    fn motion_vector(
        current_vp: Mat4,
        previous_vp: Mat4,
        current_model: Mat4,
        previous_model: Mat4,
        position: Vec3,
    ) -> glam::Vec2 {
        let current = current_vp * current_model * position.extend(1.0);
        let previous = previous_vp * previous_model * position.extend(1.0);
        if current.w <= 1e-6 || previous.w <= 1e-6 {
            return glam::Vec2::ZERO;
        }
        current.xy() / current.w - previous.xy() / previous.w
    }

    fn test_view_projection() -> Mat4 {
        let projection = glam::camera::rh::proj::directx::perspective(
            45f32.to_radians(),
            16.0 / 9.0,
            0.1,
            100.0,
        );
        let view =
            glam::camera::rh::view::look_at_mat4(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO, Vec3::Y);
        projection * view
    }

    #[test]
    fn a_still_object_under_a_still_camera_has_an_exactly_zero_vector() {
        let view_projection = test_view_projection();
        let model = Mat4::from_translation(Vec3::new(0.5, 0.2, 0.0));
        let vector = motion_vector(
            view_projection,
            view_projection,
            model,
            model,
            Vec3::new(0.0, 0.0, 0.0),
        );

        assert_eq!(vector, glam::Vec2::ZERO);
    }

    #[test]
    fn an_object_that_moved_right_has_a_vector_pointing_right() {
        let view_projection = test_view_projection();
        let vector = motion_vector(
            view_projection,
            view_projection,
            Mat4::from_translation(Vec3::new(0.6, 0.0, 0.0)),
            Mat4::IDENTITY,
            Vec3::ZERO,
        );

        assert!(
            vector.x > 0.0,
            "expected a rightward vector, got {vector:?}"
        );
        assert!(
            vector.y.abs() < 1e-5,
            "unexpected vertical motion: {vector:?}"
        );
    }

    #[test]
    fn an_object_with_no_history_gets_a_zero_vector() {
        let view_projection = test_view_projection();
        let model = Mat4::from_translation(Vec3::new(1.0, 0.0, 0.0));
        let vector = motion_vector(view_projection, view_projection, model, model, Vec3::ZERO);

        assert_eq!(vector, glam::Vec2::ZERO);
    }

    #[test]
    fn a_two_thirds_scale_rounds_to_whole_pixels() {
        assert_eq!(scaled_size(1280, 720, 0.67), (858, 482));
    }

    #[test]
    fn recalculating_the_target_size_does_not_drift() {
        let first = scaled_size(1280, 720, 0.67);
        for _ in 0..16 {
            assert_eq!(scaled_size(1280, 720, 0.67), first);
        }
    }

    #[test]
    fn a_scale_of_one_keeps_the_output_size() {
        assert_eq!(scaled_size(1280, 720, 1.0), (1280, 720));
    }

    #[test]
    fn a_tiny_target_never_rounds_to_zero() {
        assert_eq!(scaled_size(1, 1, 0.1), (1, 1));
    }

    #[test]
    fn a_missing_mesh_names_the_handle() {
        let message = RenderError::MissingMesh(MeshId(7)).to_string();
        assert!(message.contains("mesh 7"));
        assert!(message.contains("never uploaded"));
    }

    #[test]
    fn a_graph_error_reaches_the_caller_with_its_own_text() {
        let message = RenderError::Graph(GraphError::UnwrittenInput {
            pass: "tonemap",
            resource: HDR.0,
        })
        .to_string();
        assert!(message.contains("tonemap"));
        assert!(message.contains("hdr"));
    }

    fn ordered_names(debug: DebugView, overlay: bool) -> Vec<&'static str> {
        let graph = frame_graph(debug, overlay, true);
        let descs = transient_descs((640, 360), (1280, 720), overlay);
        let order = graph
            .order(&[SURFACE, SHADOW_MAP], &descs)
            .expect("both graph forms are valid");
        order.iter().map(|&index| graph.pass(index).name).collect()
    }

    #[test]
    fn the_plain_graph_writes_the_surface_directly() {
        let names = ordered_names(DebugView::Off, false);
        assert_eq!(
            names,
            vec!["shadow", "scene", "motion", "upscale", "tonemap"]
        );
        let descs = transient_descs((640, 360), (1280, 720), false);
        assert!(!descs.contains_key(&COMPOSED));
    }

    #[test]
    fn the_overlay_graph_composes_first_and_orders_the_overlay_last() {
        let names = ordered_names(DebugView::Off, true);
        assert_eq!(
            names,
            vec!["shadow", "scene", "motion", "upscale", "tonemap", "overlay"]
        );
        let descs = transient_descs((640, 360), (1280, 720), true);
        let composed = descs
            .get(&COMPOSED)
            .expect("the panel has a composed target");
        assert_eq!(composed.format, HDR_FORMAT);
        assert_eq!((composed.width, composed.height), (1280, 720));
    }

    #[test]
    fn a_shader_error_names_the_line_and_the_next_step() {
        let message = format_shader_error(
            "scene shader",
            "Shader validation error: wgsl:14:5: unknown identifier `colour`",
        );
        assert!(message.contains("line 14"));
        assert!(message.contains("scene shader"));
        assert!(message.contains("The WGSL compiler rejected"));
        assert!(message.contains("What to do: fix line 14"));
    }

    #[test]
    fn a_shader_error_without_a_line_does_not_invent_one() {
        let message = format_shader_error("post shader", "compiler gave no location");
        assert!(!message.contains("at line "));
        assert!(message.contains("no line number"));
        assert!(message.contains("What to do"));
    }

    #[test]
    fn the_texture_limit_is_checked_before_upload() {
        assert!(texture_dimensions_fit(4096, 4096, 8192));
        assert!(!texture_dimensions_fit(8193, 1, 8192));
        assert!(!texture_dimensions_fit(1, 8193, 8192));
        assert!(!texture_dimensions_fit(0, 1, 8192));
    }

    #[test]
    fn an_oversized_texture_message_names_size_and_limit() {
        let message = RenderError::TextureTooLarge {
            label: "base colour",
            width: 9000,
            height: 7000,
            limit: 8192,
        }
        .to_string();
        assert!(message.contains("9000 by 7000"));
        assert!(message.contains("8192"));
        assert!(message.contains("What to do"));
    }

    #[test]
    fn an_unsupported_surface_format_answer_has_all_three_parts() {
        let message = RendererError::NoSrgbFormat.to_string();
        assert!(message.contains("no sRGB format"));
        assert!(message.contains("cannot be encoded exactly once"));
        assert!(message.contains("What to do"));

        let message = RendererError::NoFormat.to_string();
        assert!(message.contains("no texture format"));
        assert!(message.contains("nothing can be drawn"));
        assert!(message.contains("What to do"));
    }

    #[test]
    fn both_debug_views_validate_with_the_overlay() {
        assert_eq!(
            ordered_names(DebugView::Motion, true).last(),
            Some(&"overlay")
        );
        assert_eq!(
            ordered_names(DebugView::Depth, true).last(),
            Some(&"overlay")
        );
    }

    #[test]
    fn the_last_image_pass_is_built_for_the_target_it_writes() {
        // A real surface format: a pipeline built for it cannot draw into `COMPOSED`, which is
        // exactly the mismatch that aborted the first frame with the panel open.
        let surface = wgpu::TextureFormat::Bgra8UnormSrgb;
        for (debug, overlay) in [
            (DebugView::Off, false),
            (DebugView::Off, true),
            (DebugView::Motion, true),
            (DebugView::Depth, true),
        ] {
            let target = FinalTarget::for_overlay(overlay);
            let graph = frame_graph(debug, overlay, true);
            let descs = transient_descs((640, 360), (1280, 720), overlay);
            let order = graph
                .order(&[SURFACE, SHADOW_MAP], &descs)
                .expect("the graph is valid");
            let image_pass = order
                .iter()
                .copied()
                .find(|&index| {
                    matches!(
                        graph.pass(index).kind,
                        PassKind::Tonemap | PassKind::DebugMotion | PassKind::DebugDepth
                    )
                })
                .expect("every frame has one pass that produces the final image");
            assert_eq!(graph.pass(image_pass).writes, &[target.resource()]);

            let written = if target.resource() == SURFACE {
                surface
            } else {
                descs[&target.resource()].format
            };
            assert_eq!(
                target.color_format(surface),
                written,
                "overlay {overlay}, debug {debug:?}"
            );
        }
    }
}
