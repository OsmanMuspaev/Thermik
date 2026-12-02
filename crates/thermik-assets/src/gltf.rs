//! Reading glTF files into the engine's data.
//!
//! One format is enough for M2: `.glb` and `.gltf` with embedded or side-car buffers. The
//! `gltf` crate's `import` already resolves data URIs, external files and GLB blobs, and decodes
//! the images, so this module only maps its types onto the engine's.

use std::collections::HashMap;
use std::path::Path;

use glam::Vec3;
use gltf::Error as GltfError;
use thermik_core::{
    MaterialData, MaterialId, MeshData, MeshId, TextureColorSpace, TextureData, TextureId,
    Transform, Vertex,
};

use crate::error::AssetError;
use crate::model::{Model, ModelNode};

/// Reads `path` and appends its meshes, materials and textures to the given storage.
///
/// Appending instead of replacing keeps every model loaded through one cache addressable by the
/// handles it returned.
pub(crate) fn import_model(
    path: &Path,
    meshes: &mut Vec<MeshData>,
    materials: &mut Vec<MaterialData>,
    textures: &mut Vec<TextureData>,
) -> Result<Model, AssetError> {
    let (document, buffers, images) = gltf::import(path).map_err(|source| {
        // The parser reports a missing image as a plain I/O error. Recognise the image URI from
        // the file so the caller gets a message about a texture, not about an unnamed file.
        if matches!(source, GltfError::Io(_)) {
            if let Some(image) = missing_external_image(path) {
                return AssetError::Texture {
                    model: path.to_path_buf(),
                    image,
                    source,
                };
            }
        }
        AssetError::Invalid {
            path: path.to_path_buf(),
            source,
        }
    })?;

    let image_ids = import_textures(&document, &images, textures);
    let (material_ids, default_material) = import_materials(&document, &image_ids, materials);
    mark_color_spaces(&document, &image_ids, textures);
    let mesh_ids = import_meshes(&document, &buffers, meshes);

    let mut nodes = Vec::with_capacity(document.nodes().len());
    for node in document.nodes() {
        let meshes = match node.mesh() {
            Some(mesh) => mesh
                .primitives()
                .map(|primitive| {
                    let mesh = mesh_ids[&(mesh.index(), primitive.index())];
                    let material = primitive
                        .material()
                        .index()
                        .map(|index| material_ids[&index])
                        .unwrap_or(default_material);
                    (mesh, material)
                })
                .collect(),
            None => Vec::new(),
        };
        nodes.push(ModelNode {
            name: node.name().unwrap_or("node").to_string(),
            transform: Transform::from_matrix(glam::Mat4::from_cols_array_2d(
                &node.transform().matrix(),
            )),
            meshes,
            children: node.children().map(|child| child.index()).collect(),
        });
    }

    let roots = match document
        .default_scene()
        .or_else(|| document.scenes().next())
    {
        Some(scene) => scene.nodes().map(|node| node.index()).collect(),
        // A file without a scene still has nodes; treat those without a parent as roots so that
        // nothing disappears silently.
        None => {
            let mut has_parent = vec![false; nodes.len()];
            for node in &nodes {
                for &child in &node.children {
                    if let Some(slot) = has_parent.get_mut(child) {
                        *slot = true;
                    }
                }
            }
            has_parent
                .iter()
                .enumerate()
                .filter(|(_, parent)| !**parent)
                .map(|(index, _)| index)
                .collect()
        }
    };

    Ok(Model { nodes, roots })
}

/// Finds an external image URI in a `.gltf` file whose file is not next to the model.
///
/// The glTF parser flattens image I/O into `Error::Io`; this narrow scan is only used to name the
/// offending image in the message, never to accept a file the parser would reject.
fn missing_external_image(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    for field in text.split("\"uri\"").skip(1) {
        let field = field.trim_start();
        let value = field.strip_prefix(':')?.trim_start().strip_prefix('"')?;
        let uri = value.split('"').next()?;
        let is_image = [".png", ".jpg", ".jpeg", ".webp", ".ktx2", ".tga"]
            .iter()
            .any(|extension| uri.to_ascii_lowercase().ends_with(extension));
        if is_image && !parent.join(uri).exists() {
            return Some(uri.to_string());
        }
    }
    None
}

fn import_textures(
    document: &gltf::Document,
    images: &[gltf::image::Data],
    textures: &mut Vec<TextureData>,
) -> HashMap<usize, TextureId> {
    let mut image_ids = HashMap::new();
    for image in document.images() {
        let data = &images[image.index()];
        let id = TextureId(textures.len() as u32);
        textures.push(TextureData {
            width: data.width,
            height: data.height,
            pixels: to_rgba8(data),
            color_space: TextureColorSpace::Srgb,
        });
        image_ids.insert(image.index(), id);
    }
    image_ids
}

fn import_materials(
    document: &gltf::Document,
    image_ids: &HashMap<usize, TextureId>,
    materials: &mut Vec<MaterialData>,
) -> (HashMap<usize, MaterialId>, MaterialId) {
    let mut material_ids = HashMap::new();
    for material in document.materials() {
        let pbr = material.pbr_metallic_roughness();
        let texture = pbr
            .base_color_texture()
            .and_then(|info| image_ids.get(&info.texture().source().index()).copied());
        let metallic_roughness_texture = pbr
            .metallic_roughness_texture()
            .and_then(|info| image_ids.get(&info.texture().source().index()).copied());
        let id = MaterialId(materials.len() as u32);
        materials.push(MaterialData {
            base_color: pbr.base_color_factor(),
            metallic: pbr.metallic_factor(),
            roughness: pbr.roughness_factor(),
            texture,
            metallic_roughness_texture,
        });
        // A material produced by the crate's default has no index, but the document's own
        // materials always do.
        if let Some(index) = material.index() {
            material_ids.insert(index, id);
        }
    }

    // glTF lets a primitive omit its material; the spec then means a white, fully rough surface.
    let default_material = MaterialId(materials.len() as u32);
    materials.push(MaterialData::default());
    (material_ids, default_material)
}

/// Marks each image as colour or data from the slots that reference it.
///
/// glTF defines base colour as sRGB and metallic-roughness as linear. An image used in both
/// slots is invalid input; linear wins, because a data texture read through the sRGB curve
/// changes every roughness value, while a colour texture read linearly only looks brighter.
fn mark_color_spaces(
    document: &gltf::Document,
    image_ids: &HashMap<usize, TextureId>,
    textures: &mut [TextureData],
) {
    let mut linear = std::collections::HashSet::new();
    for material in document.materials() {
        let pbr = material.pbr_metallic_roughness();
        if let Some(info) = pbr.metallic_roughness_texture() {
            linear.insert(info.texture().source().index());
        }
    }

    for (image, id) in image_ids {
        if linear.contains(image) {
            if let Some(texture) = textures.get_mut(id.0 as usize) {
                texture.color_space = TextureColorSpace::Linear;
            }
        }
    }
}

fn import_meshes(
    document: &gltf::Document,
    buffers: &[gltf::buffer::Data],
    meshes: &mut Vec<MeshData>,
) -> HashMap<(usize, usize), MeshId> {
    let mut mesh_ids = HashMap::new();
    for mesh in document.meshes() {
        for primitive in mesh.primitives() {
            let reader = primitive.reader(|buffer| Some(buffers[buffer.index()].0.as_slice()));
            let positions: Vec<[f32; 3]> = match reader.read_positions() {
                Some(positions) => positions.collect(),
                // A primitive without positions has nothing to draw.
                None => continue,
            };
            let indices: Vec<u32> = match reader.read_indices() {
                Some(indices) => indices.into_u32().collect(),
                None => (0..positions.len() as u32).collect(),
            };
            let normals: Vec<[f32; 3]> = match reader.read_normals() {
                Some(normals) => normals.collect(),
                None => compute_normals(&positions, &indices),
            };
            let uvs: Vec<[f32; 2]> = match reader.read_tex_coords(0) {
                Some(uvs) => uvs.into_f32().collect(),
                None => Vec::new(),
            };

            let vertices = positions
                .iter()
                .enumerate()
                .map(|(index, position)| Vertex {
                    position: *position,
                    normal: normals.get(index).copied().unwrap_or([0.0, 1.0, 0.0]),
                    uv: uvs.get(index).copied().unwrap_or([0.0, 0.0]),
                })
                .collect();

            let id = MeshId(meshes.len() as u32);
            meshes.push(MeshData::new(vertices, indices));
            mesh_ids.insert((mesh.index(), primitive.index()), id);
        }
    }
    mesh_ids
}

/// Area-weighted smooth normals, for files that ship positions and indices but no normals.
fn compute_normals(positions: &[[f32; 3]], indices: &[u32]) -> Vec<[f32; 3]> {
    let mut normals = vec![Vec3::ZERO; positions.len()];
    for triangle in indices.as_chunks::<3>().0 {
        let [a, b, c] = [triangle[0], triangle[1], triangle[2]].map(|index| {
            Vec3::from_array(positions.get(index as usize).copied().unwrap_or([0.0; 3]))
        });
        let normal = (b - a).cross(c - a);
        for index in triangle {
            if let Some(slot) = normals.get_mut(*index as usize) {
                *slot += normal;
            }
        }
    }
    normals
        .into_iter()
        .map(|normal| normal.normalize_or_zero().to_array())
        .collect()
}

/// Converts the decoder's output to the 8-bit RGBA the renderer uploads.
fn to_rgba8(image: &gltf::image::Data) -> Vec<u8> {
    use gltf::image::Format;

    let (channels, bytes_per_channel) = match image.format {
        Format::R8 => (1, 1),
        Format::R8G8 => (2, 1),
        Format::R8G8B8 => (3, 1),
        Format::R8G8B8A8 => (4, 1),
        Format::R16 => (1, 2),
        Format::R16G16 => (2, 2),
        Format::R16G16B16 => (3, 2),
        Format::R16G16B16A16 => (4, 2),
        Format::R32G32B32FLOAT => (3, 4),
        Format::R32G32B32A32FLOAT => (4, 4),
    };
    let sixteen_bit = matches!(
        image.format,
        Format::R16 | Format::R16G16 | Format::R16G16B16 | Format::R16G16B16A16
    );
    let float = matches!(
        image.format,
        Format::R32G32B32FLOAT | Format::R32G32B32A32FLOAT
    );

    let pixel_count = (image.width * image.height) as usize;
    let mut rgba = Vec::with_capacity(pixel_count * 4);
    for pixel in 0..pixel_count {
        let base = pixel * channels * bytes_per_channel;
        for channel in 0..4 {
            let value = if channel < channels {
                channel_at(
                    &image.pixels,
                    base + channel * bytes_per_channel,
                    sixteen_bit,
                    float,
                )
            } else {
                255
            };
            rgba.push(value);
        }
    }
    rgba
}

fn channel_at(pixels: &[u8], offset: usize, sixteen_bit: bool, float: bool) -> u8 {
    let byte = |index: usize| pixels.get(offset + index).copied().unwrap_or(0);
    if float {
        let value = f32::from_le_bytes([byte(0), byte(1), byte(2), byte(3)]);
        return (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    if sixteen_bit {
        let value = u16::from_le_bytes([byte(0), byte(1)]);
        return (value >> 8) as u8;
    }
    byte(0)
}
