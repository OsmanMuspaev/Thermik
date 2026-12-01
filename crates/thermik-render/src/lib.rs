//! Renderer, render graph and materials.
//!
//! The first milestone keeps this crate deliberately flat: one [`Renderer`] that owns the device,
//! the surface and one draw call. The render graph, materials and the rest arrive with later
//! milestones.

mod camera;
mod mesh;
mod renderer;
mod uniforms;

pub use camera::OrbitCamera;
pub use renderer::{RenderError, Renderer, RendererError};
