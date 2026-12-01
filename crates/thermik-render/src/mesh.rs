//! Geometry the renderer can draw: vertices, and the meshes built from them.

use bytemuck::{Pod, Zeroable};

/// One vertex: a position and a colour.
///
/// There is no normal yet. Without a light model a colour per vertex is what makes a rotating
/// shape readable, and the light arrives in a later milestone.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Vertex {
    /// Position in object space.
    pub position: [f32; 3],
    /// Colour in linear space, one value per channel.
    pub color: [f32; 3],
}

impl Vertex {
    /// How `wgpu` reads a buffer of these.
    pub(crate) const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
        array_stride: size_of::<Self>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
    };
}

/// A single triangle in clip space, the smallest thing that proves the pipeline is assembled.
pub(crate) const TRIANGLE: &[Vertex] = &[
    Vertex {
        position: [0.0, 0.55, 0.0],
        color: [0.9, 0.2, 0.2],
    },
    Vertex {
        position: [-0.6, -0.45, 0.0],
        color: [0.2, 0.9, 0.3],
    },
    Vertex {
        position: [0.6, -0.45, 0.0],
        color: [0.2, 0.35, 0.9],
    },
];
