//! Diagnostics data and formatting, with no window, GPU or scene dependency.

mod stats;

pub use stats::{
    FrameCounts, FrameStage, FrameStats, PassTiming, SampleWindow, TimingSource, WARMUP,
    WINDOW_CAPACITY,
};
