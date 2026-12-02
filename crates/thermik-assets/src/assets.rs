//! The asset store: one cache for models, meshes, materials and textures.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use thermik_core::{MaterialData, MaterialId, MeshData, MeshId, TextureData, TextureId};

use crate::error::AssetError;
use crate::model::Model;

/// Loads assets and keeps everything it has read, so a file is parsed once per run.
///
/// Handles are indices into the store: [`MeshId`], [`MaterialId`] and [`TextureId`] stay valid
/// for the lifetime of the store, and the renderer uses them as cache keys.
pub struct Assets {
    root: PathBuf,
    models: HashMap<PathBuf, Rc<Model>>,
    meshes: Vec<MeshData>,
    materials: Vec<MaterialData>,
    textures: Vec<TextureData>,
    disk_reads: u64,
}

impl Assets {
    /// Creates a store whose relative paths are resolved against `root`.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            models: HashMap::new(),
            meshes: Vec::new(),
            materials: Vec::new(),
            textures: Vec::new(),
            disk_reads: 0,
        }
    }

    /// The directory relative paths are resolved against.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Turns a path from the caller into the path that will be read.
    ///
    /// Absolute paths are taken as they are, so an application can point at its own assets while
    /// the examples keep working from any working directory.
    pub fn resolve(&self, path: &str) -> PathBuf {
        let path = Path::new(path);
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.root.join(path)
        }
    }

    /// Loads a glTF model, or returns the cached copy when the same file was loaded before.
    ///
    /// The returned model is cheap to clone: it shares the parsed nodes, while the meshes and
    /// textures live in this store.
    pub fn load_model(&mut self, path: &str) -> Result<Rc<Model>, AssetError> {
        let searched = self.resolve(path);
        if !searched.is_file() {
            return Err(AssetError::NotFound {
                requested: path.to_string(),
                searched,
            });
        }
        // Two spellings of the same file must share one cache entry.
        let key = searched.canonicalize().unwrap_or_else(|_| searched.clone());
        if let Some(model) = self.models.get(&key) {
            return Ok(Rc::clone(model));
        }

        self.disk_reads += 1;
        let model = Rc::new(crate::gltf::import_model(
            &key,
            &mut self.meshes,
            &mut self.materials,
            &mut self.textures,
        )?);
        self.models.insert(key, Rc::clone(&model));
        Ok(model)
    }

    /// The mesh behind a handle.
    pub fn mesh(&self, id: MeshId) -> Option<&MeshData> {
        self.meshes.get(id.0 as usize)
    }

    /// The material behind a handle.
    pub fn material(&self, id: MaterialId) -> Option<&MaterialData> {
        self.materials.get(id.0 as usize)
    }

    /// The texture behind a handle.
    pub fn texture(&self, id: TextureId) -> Option<&TextureData> {
        self.textures.get(id.0 as usize)
    }

    /// Every mesh in the store, with its handle.
    pub fn meshes(&self) -> impl Iterator<Item = (MeshId, &MeshData)> + '_ {
        self.meshes
            .iter()
            .enumerate()
            .map(|(index, mesh)| (MeshId(index as u32), mesh))
    }

    /// Every material in the store, with its handle.
    pub fn materials(&self) -> impl Iterator<Item = (MaterialId, &MaterialData)> + '_ {
        self.materials
            .iter()
            .enumerate()
            .map(|(index, material)| (MaterialId(index as u32), material))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_assets() -> Assets {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../thermik/examples/assets");
        Assets::new(root)
    }

    #[test]
    fn relative_paths_are_resolved_against_the_root() {
        let assets = Assets::new("/games/assets");
        assert_eq!(
            assets.resolve("cube.glb"),
            PathBuf::from("/games/assets/cube.glb")
        );
    }

    #[test]
    fn absolute_paths_are_taken_as_they_are() {
        let assets = Assets::new("/games/assets");
        assert_eq!(
            assets.resolve("/tmp/cube.glb"),
            PathBuf::from("/tmp/cube.glb")
        );
    }

    #[test]
    fn a_missing_file_names_the_path_that_was_searched() {
        let mut assets = Assets::new("/games/assets");
        let error = assets
            .load_model("missing.glb")
            .expect_err("the file does not exist");
        let message = error.to_string();

        assert!(message.contains("missing.glb"));
        assert!(message.contains("/games/assets/missing.glb"));
        assert!(message.contains("no file at"));
        assert!(message.contains("What to do"));
    }

    #[test]
    fn a_missing_external_texture_names_the_image_and_the_model() {
        let path = std::env::temp_dir().join(format!(
            "thermik-missing-texture-{}.gltf",
            std::process::id()
        ));
        let document = r#"{
            "asset": {"version": "2.0"},
            "scene": 0,
            "scenes": [{"nodes": [0]}],
            "nodes": [{"mesh": 0}],
            "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "material": 0}]}],
            "materials": [{"pbrMetallicRoughness": {"baseColorTexture": {"index": 0}}}],
            "textures": [{"source": 0}],
            "images": [{"uri": "missing-texture.png"}],
            "buffers": [{"uri": "data:application/octet-stream;base64,AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA", "byteLength": 36}],
            "bufferViews": [{"buffer": 0, "byteOffset": 0, "byteLength": 36}],
            "accessors": [{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0,0,0], "max": [1,1,1]}]
        }"#;
        std::fs::write(&path, document).expect("the fixture is written");
        let mut assets = Assets::new("/unused");
        let error = assets
            .load_model(path.to_str().expect("a utf-8 path"))
            .expect_err("the image does not exist");
        let message = error.to_string();

        assert!(message.contains("texture"));
        assert!(message.contains("missing-texture.png"));
        assert!(message.contains(path.to_str().expect("a utf-8 path")));
        assert!(message.contains("What to do"));
    }

    #[test]
    fn the_test_model_has_a_root_with_two_children() {
        let mut assets = test_assets();
        let model = assets.load_model("cube.glb").expect("the test model loads");

        assert_eq!(model.roots, vec![0]);
        assert_eq!(model.nodes.len(), 3);
        assert_eq!(model.nodes[0].children, vec![1, 2]);
        assert_eq!(model.nodes[1].meshes.len(), 1);
        assert_eq!(model.nodes[2].meshes.len(), 1);
    }

    #[test]
    fn the_test_model_carries_geometry_materials_and_a_texture() {
        let mut assets = test_assets();
        let model = assets.load_model("cube.glb").expect("the test model loads");

        let (mesh_id, material_id) = model.nodes[1].meshes[0];
        let mesh = assets.mesh(mesh_id).expect("the mesh is in the store");
        assert_eq!(mesh.vertices.len(), 24);
        assert_eq!(mesh.indices.len(), 36);

        let material = assets
            .material(material_id)
            .expect("the material is in the store");
        let texture_id = material.texture.expect("the checker material is textured");
        let texture = assets
            .texture(texture_id)
            .expect("the texture is in the store");
        assert_eq!((texture.width, texture.height), (8, 8));
        assert_eq!(texture.pixels.len(), 8 * 8 * 4);
        assert_eq!(texture.color_space, thermik_core::TextureColorSpace::Srgb);
        assert_eq!(material.metallic_roughness_texture, None);
    }

    #[test]
    fn the_packed_metallic_roughness_texture_is_linear_data() {
        let mut assets = test_assets();
        let model = assets
            .load_model("metal_sphere.gltf")
            .expect("the reference scene asset loads");

        let (_, material_id) = model.nodes[0].meshes[0];
        let material = assets
            .material(material_id)
            .expect("the material is in the store");
        assert_eq!(material.metallic, 1.0);
        assert_eq!(material.roughness, 1.0);

        let texture_id = material
            .metallic_roughness_texture
            .expect("the material has a packed texture");
        let texture = assets
            .texture(texture_id)
            .expect("the texture is in the store");
        assert_eq!((texture.width, texture.height), (8, 8));
        assert_eq!(texture.color_space, thermik_core::TextureColorSpace::Linear);
    }

    #[test]
    fn the_same_file_is_read_from_disk_once() {
        let mut assets = test_assets();
        let first = assets.load_model("cube.glb").expect("the test model loads");
        let second = assets
            .load_model("cube.glb")
            .expect("the cached model loads");

        assert!(Rc::ptr_eq(&first, &second));
        assert_eq!(assets.disk_reads, 1);
    }
}
