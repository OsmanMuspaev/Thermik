//! Pure automatic-tuning decisions.
//!
//! This crate receives measurements and extracted draw data. It knows nothing about `wgpu`, a
//! window, the ECS or the asset store: the facade applies the decisions it returns.

mod frustum;
mod instancing;
mod lod;
mod quality;

pub use frustum::Frustum;
pub use instancing::{draw_calls_saved, group_batches, Batch, BatchKey};
pub use lod::{choose_level, level_for, projected_coverage, LodLevel};
pub use quality::{
    Action, QualityController, QualityDecision, QualityLevel, TuningSettings, DEFAULT_TARGET_FPS,
    QUALITY_LEVELS,
};
