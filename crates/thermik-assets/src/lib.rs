//! Asset loading, caching and hot reload.
//!
//! M2 loads glTF models and keeps what it read in memory; hot reload arrives with M8. The store
//! knows nothing about the GPU: it produces the plain data in [`thermik_core`] that the renderer
//! uploads.

mod assets;
mod error;
mod gltf;
mod model;

pub use assets::Assets;
pub use error::AssetError;
pub use model::{Model, ModelNode};
