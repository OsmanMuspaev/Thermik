//! Renderer, render graph and materials.
//!
//! M2 keeps one [`Renderer`] that owns the device and the surface and draws an extracted frame:
//! a camera matrix plus a list of [`DrawItem`]s. The render graph arrives with M4, and the
//! scene never appears in this crate's API.

mod renderer;
mod texture;

pub use renderer::{
    DirectionalLightItem, DrawItem, FrameData, Lights, PointLightItem, RenderError, Renderer,
    RendererError, MAX_POINT_LIGHTS,
};
