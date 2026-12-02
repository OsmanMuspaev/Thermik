//! Scene, ECS, time and events.
//!
//! Nothing here knows about `wgpu`, a window or a GPU: the whole crate is testable without a
//! graphics device, and that is the point of the dependency rule.

mod camera;
mod entity;
mod light;
mod mesh;
mod scene;
mod time;
mod transform;
mod world;

pub use camera::Camera;
pub use entity::Entity;
pub use light::{attenuation, DirectionalLight, PointLight};
pub use mesh::{
    Aabb, MaterialData, MaterialId, MeshData, MeshId, MeshInstance, TextureColorSpace, TextureData,
    TextureId, Vertex,
};
pub use scene::{
    AutoLod, Children, DrawLayer, GlobalTransform, ModelName, Parent, Scene, SceneError, Spin,
};
pub use time::Time;
pub use transform::Transform;
pub use world::World;
