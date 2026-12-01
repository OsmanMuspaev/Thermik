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

/// Half the edge of the cube, so a cube of edge one sits on the origin.
const HALF: f32 = 0.5;

/// One side of the cube: four corners in order and the colour the side is painted.
struct Face {
    corners: [[f32; 3]; 4],
    color: [f32; 3],
}

/// Six sides, each its own colour, so a turn is visible without a light model.
const FACES: [Face; 6] = [
    Face {
        corners: [
            [HALF, -HALF, HALF],
            [HALF, -HALF, -HALF],
            [HALF, HALF, -HALF],
            [HALF, HALF, HALF],
        ],
        color: [0.85, 0.25, 0.22],
    },
    Face {
        corners: [
            [-HALF, -HALF, -HALF],
            [-HALF, -HALF, HALF],
            [-HALF, HALF, HALF],
            [-HALF, HALF, -HALF],
        ],
        color: [0.24, 0.70, 0.35],
    },
    Face {
        corners: [
            [-HALF, HALF, HALF],
            [HALF, HALF, HALF],
            [HALF, HALF, -HALF],
            [-HALF, HALF, -HALF],
        ],
        color: [0.28, 0.45, 0.88],
    },
    Face {
        corners: [
            [-HALF, -HALF, -HALF],
            [HALF, -HALF, -HALF],
            [HALF, -HALF, HALF],
            [-HALF, -HALF, HALF],
        ],
        color: [0.90, 0.78, 0.25],
    },
    Face {
        corners: [
            [-HALF, -HALF, HALF],
            [HALF, -HALF, HALF],
            [HALF, HALF, HALF],
            [-HALF, HALF, HALF],
        ],
        color: [0.75, 0.35, 0.80],
    },
    Face {
        corners: [
            [HALF, -HALF, -HALF],
            [-HALF, -HALF, -HALF],
            [-HALF, HALF, -HALF],
            [HALF, HALF, -HALF],
        ],
        color: [0.25, 0.75, 0.80],
    },
];

/// A cube of edge one, centred on the origin, as vertices and triangle indices.
pub(crate) fn cube() -> (Vec<Vertex>, Vec<u16>) {
    let mut vertices = Vec::with_capacity(FACES.len() * 4);
    let mut indices = Vec::with_capacity(FACES.len() * 6);

    for face in &FACES {
        let base = vertices.len() as u16;
        for corner in face.corners {
            vertices.push(Vertex {
                position: corner,
                color: face.color,
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    (vertices, indices)
}
