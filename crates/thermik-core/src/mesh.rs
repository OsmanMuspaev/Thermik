//! CPU-side geometry, textures and materials.
//!
//! These are plain data with no GPU types in them: the asset loader fills them in, the renderer
//! uploads them. Keeping the contract here lets `thermik-assets` and `thermik-render` stay
//! independent of each other.

use bytemuck::{Pod, Zeroable};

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

/// A mesh ready for upload: vertices and triangle indices.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshData {
    /// Vertices, indexed by [`MeshData::indices`].
    pub vertices: Vec<Vertex>,
    /// Triangle indices into `vertices`.
    pub indices: Vec<u32>,
}

/// An image decoded to 8-bit RGBA in the sRGB colour space.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextureData {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width * height * 4` bytes, row-major, no padding.
    pub pixels: Vec<u8>,
}

/// A material's parameters, as read from the asset.
///
/// M2 draws with the base colour and its texture; metallic and roughness are carried because the
/// glTF file has them and M3 needs them, not because this milestone shades with them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialData {
    /// Base colour factor, linear, RGBA.
    pub base_color: [f32; 4],
    /// Metallic factor, 0 to 1.
    pub metallic: f32,
    /// Roughness factor, 0 to 1.
    pub roughness: f32,
    /// Base colour texture, when the material has one.
    pub texture: Option<TextureId>,
}

impl Default for MaterialData {
    fn default() -> Self {
        Self {
            base_color: [1.0, 1.0, 1.0, 1.0],
            metallic: 0.0,
            roughness: 1.0,
            texture: None,
        }
    }
}

/// Handle to a mesh in [`Assets`](crate::Assets).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MeshId(pub u32);

/// Handle to a material in [`Assets`](crate::Assets).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MaterialId(pub u32);

/// Handle to a texture in [`Assets`](crate::Assets).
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
