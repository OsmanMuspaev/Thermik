//! Why an application could not run.

use std::fmt;

use thermik_assets::AssetError;
use thermik_core::SceneError;
use thermik_render::{RenderError, RendererError};

/// Everything the public API can fail with.
#[derive(Debug)]
pub enum Error {
    /// The scene cannot be shown as it is.
    Scene(SceneError),
    /// A model or texture could not be loaded.
    Asset(AssetError),
    /// The graphics device could not be created.
    Renderer(RendererError),
    /// A frame could not be drawn.
    Render(RenderError),
    /// The window or the event loop stopped with an error of its own.
    Platform(String),
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Scene(error) => error.fmt(formatter),
            Self::Asset(error) => error.fmt(formatter),
            Self::Renderer(error) => error.fmt(formatter),
            Self::Render(error) => error.fmt(formatter),
            Self::Platform(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Scene(error) => Some(error),
            Self::Asset(error) => Some(error),
            Self::Renderer(error) => Some(error),
            Self::Render(error) => Some(error),
            Self::Platform(_) => None,
        }
    }
}

impl From<SceneError> for Error {
    fn from(error: SceneError) -> Self {
        Self::Scene(error)
    }
}

impl From<AssetError> for Error {
    fn from(error: AssetError) -> Self {
        Self::Asset(error)
    }
}

impl From<RendererError> for Error {
    fn from(error: RendererError) -> Self {
        Self::Renderer(error)
    }
}

impl From<RenderError> for Error {
    fn from(error: RenderError) -> Self {
        Self::Render(error)
    }
}
