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

/// A mesh ready for upload: vertices and triangle indices.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshData {
    /// Vertices, indexed by [`MeshData::indices`].
    pub vertices: Vec<Vertex>,
    /// Triangle indices into `vertices`.
    pub indices: Vec<u32>,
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
