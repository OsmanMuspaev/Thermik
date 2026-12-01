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
    }
}
