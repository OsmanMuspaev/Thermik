//! CPU-side geometry, textures and materials.
//!
//! These are plain data with no GPU types in them: the asset loader fills them in, the renderer
//! uploads them. Keeping the contract here lets `thermik-assets` and `thermik-render` stay
//! independent of each other.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;

/// One vertex as the renderer consumes it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Vertex {
    /// Position in object space.
    pub position: [f32; 3],
    /// Normal in object space, unit length when the asset provided one.
    pub normal: [f32; 3],
    /// Texture coordinates, zero when the asset has no UV channel.
    pub uv: [f32; 2],
}

/// An axis-aligned box in world or object space.
///
/// Frustum tests and the light camera need bounds before the renderer touches a frame, so the
/// box lives with the CPU-side data instead of being recomputed from vertices every frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    /// Minimum corner.
    pub min: Vec3,
    /// Maximum corner.
    pub max: Vec3,
}

impl Default for Aabb {
    fn default() -> Self {
        Self::EMPTY
    }
}

impl Aabb {
    /// An empty box that any union replaces.
    pub const EMPTY: Self = Self {
        min: Vec3::splat(f32::INFINITY),
        max: Vec3::splat(f32::NEG_INFINITY),
    };

    /// The smallest box containing every vertex.
    pub fn from_vertices(vertices: &[Vertex]) -> Self {
        let mut bounds = Self::EMPTY;
        for vertex in vertices {
            let position = Vec3::from_array(vertex.position);
            bounds.min = bounds.min.min(position);
            bounds.max = bounds.max.max(position);
        }
        bounds
    }

    /// Whether no vertex has been added yet.
    pub fn is_empty(&self) -> bool {
        self.min.x > self.max.x
    }

    /// The smallest box containing both inputs.
    pub fn union(self, other: Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    /// The box around the eight transformed corners, which stays correct under rotation.
    pub fn transformed(self, matrix: glam::Mat4) -> Self {
        if self.is_empty() {
            return self;
        }
        let mut bounds = Self::EMPTY;
        for index in 0..8 {
            let corner = Vec3::new(
                if index & 1 == 0 {
                    self.min.x
                } else {
                    self.max.x
                },
                if index & 2 == 0 {
                    self.min.y
                } else {
                    self.max.y
                },
                if index & 4 == 0 {
                    self.min.z
                } else {
                    self.max.z
                },
            );
            let world = matrix.transform_point3(corner);
            bounds.min = bounds.min.min(world);
            bounds.max = bounds.max.max(world);
        }
        bounds
    }

    /// Centre of the box; undefined for an empty box.
    pub fn center(self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    /// Half-extents of the box; undefined for an empty box.
    pub fn extents(self) -> Vec3 {
        (self.max - self.min) * 0.5
    }
}

/// A mesh ready for upload: vertices, triangle indices and object-space bounds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshData {
    /// Vertices, indexed by [`MeshData::indices`].
    pub vertices: Vec<Vertex>,
    /// Triangle indices into `vertices`.
    pub indices: Vec<u32>,
    /// Bounds of `vertices`, computed once when the mesh is created.
    pub bounds: Aabb,
}

impl MeshData {
    /// Builds a mesh and computes its bounds once.
    pub fn new(vertices: Vec<Vertex>, indices: Vec<u32>) -> Self {
        let bounds = Aabb::from_vertices(&vertices);
        Self {
            vertices,
            indices,
            bounds,
        }
    }

    /// Number of triangles the mesh contains.
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// A coarse box around the same object-space bounds.
    ///
    /// The box is generated from the mesh rather than loaded, so it needs no external asset and
    /// no licence decision. Distant objects use it to keep the vertex count bounded.
    pub fn simplified(&self) -> Self {
        if self.bounds.is_empty() {
            return self.clone();
        }
        let min = self.bounds.min.to_array();
        let max = self.bounds.max.to_array();
        let corners = [
            [min[0], min[1], min[2]],
            [max[0], min[1], min[2]],
            [max[0], max[1], min[2]],
            [min[0], max[1], min[2]],
            [min[0], min[1], max[2]],
            [max[0], min[1], max[2]],
            [max[0], max[1], max[2]],
            [min[0], max[1], max[2]],
        ];
        let triangles: [[usize; 3]; 12] = [
            [0, 2, 1],
            [0, 3, 2], // back
            [4, 5, 6],
            [4, 6, 7], // front
            [0, 4, 7],
            [0, 7, 3], // left
            [1, 2, 6],
            [1, 6, 5], // right
            [0, 1, 5],
            [0, 5, 4], // bottom
            [3, 7, 6],
            [3, 6, 2], // top
        ];
        let normals: [[f32; 3]; 6] = [
            [0.0, 0.0, -1.0],
            [0.0, 0.0, 1.0],
            [-1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, -1.0, 0.0],
            [0.0, 1.0, 0.0],
        ];
        let mut vertices = Vec::with_capacity(36);
        let mut indices = Vec::with_capacity(36);
        for (triangle_index, triangle) in triangles.iter().enumerate() {
            let normal = normals[triangle_index / 2];
            for &corner in triangle {
                let base = vertices.len() as u32;
                vertices.push(Vertex {
                    position: corners[corner],
                    normal,
                    uv: [0.0, 0.0],
                });
                indices.push(base);
            }
        }
        Self::new(vertices, indices)
    }
}

/// How the bytes of a texture are meant to be read.
///
/// glTF stores two kinds of image: colour, encoded in sRGB, and data such as roughness and
/// metallic, stored linearly. Sampling the second kind as sRGB shifts every value, which turns a
/// correct material into a wrong one without any error being raised.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextureColorSpace {
    /// Colour data, encoded in sRGB; the GPU converts it to linear when it is sampled.
    #[default]
    Srgb,
    /// Non-colour data, used as stored.
    Linear,
}

/// An image decoded to 8-bit RGBA.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextureData {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width * height * 4` bytes, row-major, no padding.
    pub pixels: Vec<u8>,
    /// Whether the bytes are colour or data.
    pub color_space: TextureColorSpace,
}

/// A material's parameters, as read from the asset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialData {
    /// Base colour factor, linear, RGBA.
    pub base_color: [f32; 4],
    /// Metallic factor, 0 to 1, multiplied with the blue channel of the packed texture.
    pub metallic: f32,
    /// Roughness factor, 0 to 1, multiplied with the green channel of the packed texture.
    pub roughness: f32,
    /// Base colour texture, when the material has one.
    pub texture: Option<TextureId>,
    /// Packed metallic-roughness texture: green is roughness, blue is metallic, red and alpha
    /// are unused. Linear data, never sRGB.
    pub metallic_roughness_texture: Option<TextureId>,
}

impl Default for MaterialData {
    fn default() -> Self {
        Self {
            base_color: [1.0, 1.0, 1.0, 1.0],
            metallic: 0.0,
            roughness: 1.0,
            texture: None,
            metallic_roughness_texture: None,
        }
    }
}

/// Handle to a mesh in the asset store.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MeshId(pub u32);

/// Handle to a material in the asset store.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MaterialId(pub u32);

/// Handle to a texture in the asset store.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TextureId(pub u32);

/// What to draw for one entity: a mesh and the material it is drawn with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeshInstance {
    /// Geometry to draw.
    pub mesh: MeshId,
    /// Material to draw it with.
    pub material: MaterialId,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn box_mesh() -> MeshData {
        let vertices = [
            Vertex {
                position: [-1.0, -2.0, -3.0],
                ..Vertex::default()
            },
            Vertex {
                position: [4.0, 6.0, 8.0],
                ..Vertex::default()
            },
        ];
        MeshData::new(vertices.to_vec(), vec![0, 1, 0])
    }

    #[test]
    fn a_mesh_computes_its_bounds_when_it_is_created() {
        let mesh = box_mesh();
        assert_eq!(mesh.bounds.min, Vec3::new(-1.0, -2.0, -3.0));
        assert_eq!(mesh.bounds.max, Vec3::new(4.0, 6.0, 8.0));
    }

    #[test]
    fn a_simplified_mesh_keeps_the_same_bounds_and_has_twelve_triangles() {
        let full = box_mesh();
        let simple = full.simplified();

        assert_eq!(simple.bounds, full.bounds);
        assert_eq!(simple.triangle_count(), 12);
        assert!(simple
            .vertices
            .iter()
            .all(|vertex| Vec3::from_array(vertex.normal).length() > 0.99));
    }

    #[test]
    fn an_empty_mesh_simplifies_to_itself() {
        let empty = MeshData::default();
        assert_eq!(empty.simplified(), empty);
    }
}
