//! Renderer, render graph and materials.
//!
//! One [`Renderer`] owns the device and the surface and draws an extracted frame: a camera
//! matrix plus a list of [`DrawItem`]s. The scene never appears in this crate's API. The frame
//! runs through a small render graph, so passes declare their targets and an upscaler has a
//! place to be inserted.

mod font;
mod graph;
mod jitter;
mod overlay;
mod renderer;
mod texture;
mod timing;

pub use graph::GraphError;
pub use renderer::{
    format_shader_error, texture_dimensions_fit, DirectionalLightItem, DrawBatch, DrawItem,
    FrameData, FrameOutcome, Lights, PointLightItem, RenderError, Renderer, RendererError,
    MAX_POINT_LIGHTS,
};
