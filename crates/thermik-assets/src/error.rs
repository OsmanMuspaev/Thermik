//! Why an asset could not be loaded.

use std::fmt;
use std::path::PathBuf;

use gltf::Error as GltfError;

/// A failure while resolving or reading an asset.
#[derive(Debug)]
pub enum AssetError {
    /// The file does not exist where the engine looked for it.
    NotFound {
        /// The path as the caller wrote it.
        requested: String,
        /// The absolute path that was tried.
        searched: PathBuf,
    },
    /// The file exists but the glTF reader rejected it.
    Invalid {
        /// The absolute path that was read.
        path: PathBuf,
        /// What the reader reported.
        source: GltfError,
    },
    /// An external image named by the glTF file could not be read.
    Texture {
        /// The model that references the image.
        model: PathBuf,
        /// The image URI as written in the glTF file.
        image: String,
        /// What the reader reported.
        source: GltfError,
    },
}

impl fmt::Display for AssetError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound {
                requested,
                searched,
            } => write!(
                formatter,
                "the model `{requested}` was not found: no file at {}.\n\
                 What to do: check the path; a relative path is resolved against the example's \
                 assets directory, so `cube.glb` means a file in that directory.",
                searched.display()
            ),
            Self::Invalid { path, source } => write!(
                formatter,
                "the model at {} is not a valid glTF file: {source}.\n\
                 What to do: export it again as .gltf or .glb and check that its buffers and \
                 images are embedded or sit next to it.",
                path.display()
            ),
            Self::Texture {
                model,
                image,
                source,
            } => write!(
                formatter,
                "the texture `{image}` used by the model at {} could not be read: {source}.\n\
                 The glTF file names an external image that is missing or unreadable.\n\
                 What to do: put `{image}` next to the model or export the model with the image \
                 embedded in the .glb.",
                model.display()
            ),
        }
    }
}

impl std::error::Error for AssetError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::NotFound { .. } => None,
            Self::Invalid { source, .. } | Self::Texture { source, .. } => Some(source),
        }
    }
}
