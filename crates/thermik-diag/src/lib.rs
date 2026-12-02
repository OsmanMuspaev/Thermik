//! Diagnostics data and formatting, with no window, GPU or scene dependency.

mod advice;
mod decision;
mod overlay;
mod stats;

pub use advice::advice;
pub use decision::{Decision, DecisionLog, DECISION_CAPACITY};
pub use overlay::lines;
pub use stats::{
    FrameCounts, FrameStage, FrameStats, PassTiming, SampleWindow, TimingSource, WARMUP,
    WINDOW_CAPACITY,
};
