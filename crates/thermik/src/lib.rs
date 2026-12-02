//! The public facade, the only crate a user names.
//!
//! A typical application is a builder chain:
//!
//! ```no_run
//! use thermik::prelude::*;
//!
//! fn main() -> thermik::Result<()> {
//!     App::new()
//!         .window("My game", 1280, 720)
//!         .scene(|scene| {
//!             scene.add(model("tree.glb"));
//!             scene.add(camera().at(0.0, 2.0, 5.0));
//!         })
//!         .run()
//! }
//! ```

mod app;
mod automation;
mod bench;
mod error;
pub mod light;
mod scene;

pub use app::App;
pub use error::Error;
pub use scene::{camera, model, CameraSpec, IntoSceneItem, ModelSpec, SceneBuilder};

/// The result type every fallible entry point returns.
pub type Result<T> = std::result::Result<T, Error>;

/// Everything a typical application needs, in one `use`.
pub mod prelude {
    pub use crate::light;
    pub use crate::scene::{camera, model};
    pub use crate::{App, Error, Result};
}

pub use thermik_assets as assets;
pub use thermik_audio as audio;
pub use thermik_auto as auto;
pub use thermik_core as core;
pub use thermik_diag as diag;
pub use thermik_physics as physics;
pub use thermik_platform as platform;
pub use thermik_render as render;
pub use thermik_script as script;
