//! Per-frame measurements, kept per application instance.

use std::collections::HashMap;
use std::time::Duration;

use crate::decision::DecisionLog;

/// Durations kept for one measurement: two seconds at 60 Hz.
pub const WINDOW_CAPACITY: usize = 120;

/// The first second of a run includes shader compilation and asset upload.
pub const WARMUP: Duration = Duration::from_secs(1);

/// Where a pass duration was measured. The two sources must never share a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimingSource {
    /// A timestamp pair written by the GPU around the pass.
    GpuTimestamp,
    /// A CPU `Instant` around the `encode_*` call for the pass.
    CpuEncode,
}

impl TimingSource {
    /// The short label shown next to a timing in the overlay.
    pub fn label(self) -> &'static str {
        match self {
            Self::GpuTimestamp => "gpu",
            Self::CpuEncode => "cpu encode",
        }
    }
}

/// The four stages of the frame loop the facade measures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FrameStage {
    /// Draining accumulated input into camera state.
    Input,
    /// Simulation and game logic.
    Update,
    /// Reading the scene into renderer data.
    Extract,
    /// Encoding and submitting the render graph.
    Render,
}

impl FrameStage {
    /// All stages in the order they run.
    pub const ALL: [Self; 4] = [Self::Input, Self::Update, Self::Extract, Self::Render];

    /// The short label shown in the overlay.
    pub fn label(self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::Update => "update",
            Self::Extract => "extract",
            Self::Render => "render",
        }
    }

    fn index(self) -> usize {
        match self {
            Self::Input => 0,
            Self::Update => 1,
            Self::Extract => 2,
            Self::Render => 3,
        }
    }
}

/// A rolling window of durations in milliseconds.
#[derive(Clone, Debug, PartialEq)]
pub struct SampleWindow {
    samples: Vec<f64>,
}

impl Default for SampleWindow {
    fn default() -> Self {
        Self::new()
    }
}

impl SampleWindow {
    /// An empty window that keeps [`WINDOW_CAPACITY`] samples.
    pub fn new() -> Self {
        Self {
            samples: Vec::with_capacity(WINDOW_CAPACITY),
        }
    }

    /// Adds one duration, dropping the oldest sample when the window is full.
    ///
    /// Non-finite and negative durations are ignored: a broken clock must not poison the
    /// statistics the advice rules read.
    pub fn push_ms(&mut self, milliseconds: f64) {
        if !milliseconds.is_finite() || milliseconds < 0.0 {
            return;
        }
        if self.samples.len() == WINDOW_CAPACITY {
            self.samples.remove(0);
        }
        self.samples.push(milliseconds);
    }

    /// Whether no sample has been recorded yet.
    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    /// Number of samples currently held.
    pub fn len(&self) -> usize {
        self.samples.len()
    }

    /// The median sample, or zero for an empty window.
    pub fn median_ms(&self) -> f64 {
        if self.samples.is_empty() {
            return 0.0;
        }
        let mut sorted = self.samples.clone();
        sorted.sort_by(f64::total_cmp);
        let middle = sorted.len() / 2;
        if sorted.len().is_multiple_of(2) {
            (sorted[middle - 1] + sorted[middle]) * 0.5
        } else {
            sorted[middle]
        }
    }

    /// The slowest sample, or zero for an empty window.
    pub fn max_ms(&self) -> f64 {
        self.samples.iter().copied().fold(0.0, f64::max)
    }

    /// The samples in the order they were recorded.
    pub fn samples(&self) -> &[f64] {
        &self.samples
    }
}

/// Timings for one render graph pass.
#[derive(Clone, Debug, PartialEq)]
pub struct PassTiming {
    /// The pass name shown in the overlay.
    pub name: &'static str,
    /// Where the duration came from.
    pub source: TimingSource,
    /// The rolling window of pass durations.
    pub window: SampleWindow,
}

/// Counts extracted from one frame, without any scene or GPU types.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameCounts {
    /// Draw calls encoded in the frame.
    pub draw_call_count: usize,
    /// Objects the renderer considered.
    pub object_count: usize,
    /// Triangles submitted by the draw calls.
    pub triangle_count: usize,
    /// Point lights that reached the shader.
    pub point_light_count: usize,
    /// Whether automatic decisions were enabled for this frame.
    pub automation_enabled: bool,
    /// Target frame rate in frames per second, whether or not automation is on.
    pub target_fps: f32,
    /// Render scale from `THERMIK_SCALE`.
    pub frame_scale: f32,
    /// Side length of the directional shadow map, in texels.
    pub shadow_size: u32,
    /// Objects skipped by the camera frustum.
    pub culled_object_count: usize,
    /// Objects drawn through an instance batch.
    pub instanced_object_count: usize,
    /// Instance draws used by the frame.
    pub batch_count: usize,
    /// Objects drawn with generated simplified geometry.
    pub simplified_object_count: usize,
    /// Width of the scene targets.
    pub render_width: u32,
    /// Height of the scene targets.
    pub render_height: u32,
    /// Width of the output surface.
    pub output_width: u32,
    /// Height of the output surface.
    pub output_height: u32,
}

/// All diagnostics of one application instance.
///
/// Nothing here is global: two applications in one process own two independent copies. The
/// facade skips the first second so compilation and asset upload never become a "slow frame".
#[derive(Clone, Debug, Default)]
pub struct FrameStats {
    stages: [SampleWindow; 4],
    passes: Vec<PassTiming>,
    frame_time: SampleWindow,
    counts: FrameCounts,
    model_counts: HashMap<String, usize>,
    decisions: DecisionLog,
}

impl FrameStats {
    /// Empty statistics for one application.
    pub fn new() -> Self {
        Self::default()
    }

    /// Records the full frame interval, skipping the warmup second.
    pub fn record_frame(&mut self, elapsed: Duration, interval: Duration) {
        if elapsed < WARMUP {
            return;
        }
        self.frame_time.push_ms(interval.as_secs_f64() * 1000.0);
    }

    /// Records one frame stage, skipping the warmup second.
    pub fn record_stage(&mut self, elapsed: Duration, stage: FrameStage, duration: Duration) {
        if elapsed < WARMUP {
            return;
        }
        self.stages[stage.index()].push_ms(duration.as_secs_f64() * 1000.0);
    }

    /// Records one pass duration from the source that actually measured it.
    pub fn record_pass(
        &mut self,
        elapsed: Duration,
        name: &'static str,
        source: TimingSource,
        duration: Duration,
    ) {
        if elapsed < WARMUP {
            return;
        }
        let timing = if let Some(existing) = self.passes.iter_mut().find(|item| item.name == name) {
            existing
        } else {
            self.passes.push(PassTiming {
                name,
                source,
                window: SampleWindow::new(),
            });
            self.passes.last_mut().expect("a pass was just pushed")
        };
        timing.source = source;
        timing.window.push_ms(duration.as_secs_f64() * 1000.0);
    }

    /// Replaces the counts of the most recent frame.
    pub fn set_counts(&mut self, counts: FrameCounts) {
        self.counts = counts;
    }

    /// Counts of the most recent frame.
    pub fn counts(&self) -> &FrameCounts {
        &self.counts
    }

    /// Replaces one count while leaving the others untouched.
    pub fn counts_mut(&mut self) -> &mut FrameCounts {
        &mut self.counts
    }

    /// Replaces the number of drawable objects per model name.
    ///
    /// The facade extracts these from the scene; the renderer never sees a model name.
    pub fn set_model_counts(&mut self, counts: HashMap<String, usize>) {
        self.model_counts = counts;
    }

    /// Drawable objects per model name in the most recent frame.
    pub fn model_counts(&self) -> &HashMap<String, usize> {
        &self.model_counts
    }

    /// The same counts, mutable so the facade can fill them without an extra allocation.
    pub fn model_counts_mut(&mut self) -> &mut HashMap<String, usize> {
        &mut self.model_counts
    }

    /// Recent automation decisions, oldest first.
    pub fn decisions(&self) -> &DecisionLog {
        &self.decisions
    }

    /// Adds one decision to this application's log.
    pub fn record_decision(&mut self, decision: crate::Decision) {
        self.decisions.push(decision);
    }

    /// Clears the decision log, which manual mode does once at startup.
    pub fn clear_decisions(&mut self) {
        self.decisions.clear();
    }

    /// Full frame intervals after warmup.
    pub fn frame_time(&self) -> &SampleWindow {
        &self.frame_time
    }

    /// Timings of one stage.
    pub fn stage(&self, stage: FrameStage) -> &SampleWindow {
        &self.stages[stage.index()]
    }

    /// Timings of the render graph passes, in declaration order.
    pub fn passes(&self) -> &[PassTiming] {
        &self.passes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after_warmup() -> Duration {
        WARMUP + Duration::from_millis(1)
    }

    fn milliseconds(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    #[test]
    fn the_median_of_an_odd_window_is_the_middle_sample() {
        let mut window = SampleWindow::new();
        for value in [30, 10, 20] {
            window.push_ms(value as f64);
        }
        assert_eq!(window.median_ms(), 20.0);
    }

    #[test]
    fn the_median_of_an_even_window_averages_the_two_middle_samples() {
        let mut window = SampleWindow::new();
        for value in [10, 30, 20, 40] {
            window.push_ms(value as f64);
        }
        assert_eq!(window.median_ms(), 25.0);
    }

    #[test]
    fn an_empty_window_reports_zero_without_panicking() {
        let window = SampleWindow::new();
        assert!(window.is_empty());
        assert_eq!(window.median_ms(), 0.0);
        assert_eq!(window.max_ms(), 0.0);
    }

    #[test]
    fn the_window_keeps_only_the_last_one_hundred_and_twenty_samples() {
        let mut window = SampleWindow::new();
        for value in 0..(WINDOW_CAPACITY + 10) {
            window.push_ms(value as f64);
        }
        assert_eq!(window.len(), WINDOW_CAPACITY);
        assert_eq!(window.samples()[0], 10.0);
        assert_eq!(window.max_ms(), (WINDOW_CAPACITY + 9) as f64);
    }

    #[test]
    fn invalid_clock_samples_are_ignored() {
        let mut window = SampleWindow::new();
        window.push_ms(f64::NAN);
        window.push_ms(-1.0);
        window.push_ms(4.0);
        assert_eq!(window.samples(), &[4.0]);
    }

    #[test]
    fn the_first_second_does_not_enter_the_stage_sample() {
        let mut stats = FrameStats::new();
        stats.record_stage(
            Duration::from_millis(999),
            FrameStage::Render,
            milliseconds(80),
        );
        stats.record_stage(after_warmup(), FrameStage::Render, milliseconds(4));

        assert_eq!(stats.stage(FrameStage::Render).samples(), &[4.0]);
    }

    #[test]
    fn the_warmup_applies_to_frame_intervals_and_passes_too() {
        let mut stats = FrameStats::new();
        stats.record_frame(Duration::from_millis(500), milliseconds(90));
        stats.record_frame(after_warmup(), milliseconds(17));
        stats.record_pass(
            Duration::from_millis(500),
            "scene",
            TimingSource::CpuEncode,
            milliseconds(80),
        );
        stats.record_pass(
            after_warmup(),
            "scene",
            TimingSource::CpuEncode,
            milliseconds(6),
        );

        assert_eq!(stats.frame_time().samples(), &[17.0]);
        assert_eq!(stats.passes()[0].window.samples(), &[6.0]);
    }

    #[test]
    fn a_pass_keeps_the_source_that_measured_it() {
        let mut stats = FrameStats::new();
        stats.record_pass(
            after_warmup(),
            "shadow",
            TimingSource::GpuTimestamp,
            milliseconds(2),
        );
        stats.record_pass(
            after_warmup(),
            "tonemap",
            TimingSource::CpuEncode,
            milliseconds(1),
        );

        assert_eq!(stats.passes()[0].source, TimingSource::GpuTimestamp);
        assert_eq!(stats.passes()[0].source.label(), "gpu");
        assert_eq!(stats.passes()[1].source.label(), "cpu encode");
    }

    #[test]
    fn an_unmeasured_stage_has_an_empty_window() {
        let stats = FrameStats::new();
        assert!(stats.stage(FrameStage::Input).is_empty());
    }

    #[test]
    fn two_instances_do_not_share_samples() {
        let mut first = FrameStats::new();
        let second = FrameStats::new();
        first.record_stage(after_warmup(), FrameStage::Input, milliseconds(3));

        assert_eq!(first.stage(FrameStage::Input).len(), 1);
        assert!(second.stage(FrameStage::Input).is_empty());
    }

    #[test]
    fn two_instances_do_not_share_decisions() {
        let mut first = FrameStats::new();
        let second = FrameStats::new();
        first.record_decision(crate::Decision {
            frame: 1,
            feature: "quality".to_string(),
            reason: "sustained overrun".to_string(),
            before: "scale 1.00".to_string(),
            after: "scale 0.85".to_string(),
        });

        assert!(!first.decisions().is_empty());
        assert!(second.decisions().is_empty());
    }
}
