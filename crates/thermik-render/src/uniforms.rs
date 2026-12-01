//! The values the vertex shader reads once per frame.

use bytemuck::{Pod, Zeroable};

/// Matrices for one frame.
///
/// The layout is column-major and matches `mat4x4<f32>` in WGSL, which is why the matrices are
/// stored as they come out of `glam` rather than transposed.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Uniforms {
    /// Object space to clip space: projection times view.
    pub view_projection: [[f32; 4]; 4],
    /// Object space to world space.
    pub model: [[f32; 4]; 4],
}
