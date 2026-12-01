//! Frame-time statistics for a reference scene.
//!
//! `criterion` repeats a pure call and reports its distribution; a frame has a GPU, a present and
//! a clock, so the engine times its own loop instead. The numbers this module prints are the ones
//! [metrics](../docs/en/metrics.md) records.

use std::time::Duration;

/// Target frame time: one frame at 60 Hz.
///
/// A panel locked to 60 Hz delivers a frame every 16.68 ms, so the share over this exact value
/// measures vsync jitter rather than the engine. It is still reported, and a second share is
/// measured over [`HITCH_FRAME_TIME`], which is what a person actually feels.
pub(crate) const TARGET_FRAME_TIME: Duration = Duration::from_micros(16_667);

/// A frame that misses its slot on a 60 Hz display takes at least two intervals. One and a half
/// of them separates a real hitch from ordinary jitter around the refresh.
pub(crate) const HITCH_FRAME_TIME: Duration = Duration::from_micros(25_000);

/// Frames in the first second include shader compilation and asset upload, so they are not part
/// of the measurement.
const WARMUP: Duration = Duration::from_secs(1);

/// Collects frame intervals and prints a summary when the application ends.
pub(crate) struct FrameTimer {
    enabled: bool,
    samples: Vec<Duration>,
}

impl FrameTimer {
    /// A timer that records only when `enabled`, which is how `THERMIK_BENCH` turns it on.
    pub(crate) fn new(enabled: bool) -> Self {
        Self {
            enabled,
            samples: Vec::new(),
        }
    }

    /// Records one frame: `elapsed` is the time since the application started, `interval` the
    /// time since the previous frame began.
    pub(crate) fn record(&mut self, elapsed: Duration, interval: Duration) {
        if !self.enabled || elapsed < WARMUP || interval.is_zero() {
            return;
        }
        self.samples.push(interval);
    }

    /// Prints the summary, or why there is none.
    pub(crate) fn report(&self) {
        if !self.enabled {
            return;
        }
        match self.summary() {
            Some(summary) => println!("{summary}"),
            None => println!("bench: the run ended inside the one-second warmup; nothing measured"),
        }
    }

    /// The summary line, or `None` when the timer is off or saw no frames.
    pub(crate) fn summary(&self) -> Option<String> {
        if !self.enabled || self.samples.is_empty() {
            return None;
        }
        let mut sorted = self.samples.clone();
        sorted.sort_unstable();
        let middle = sorted.len() / 2;
        let median = if sorted.len().is_multiple_of(2) {
            (sorted[middle - 1] + sorted[middle]) / 2
        } else {
            sorted[middle]
        };
        let total: Duration = self.samples.iter().sum();
        let average_fps = self.samples.len() as f64 / total.as_secs_f64();
        let share_over = |limit: Duration| {
            let count = self
                .samples
                .iter()
                .filter(|interval| **interval > limit)
                .count();
            count as f64 / self.samples.len() as f64 * 100.0
        };

        Some(format!(
            "bench: frames {}, median {:.2} ms ({:.1} fps), average {:.1} fps, \
             over {:.2} ms {:.2}%, over {:.2} ms {:.2}%",
            self.samples.len(),
            median.as_secs_f64() * 1000.0,
            1.0 / median.as_secs_f64(),
            average_fps,
            TARGET_FRAME_TIME.as_secs_f64() * 1000.0,
            share_over(TARGET_FRAME_TIME),
            HITCH_FRAME_TIME.as_secs_f64() * 1000.0,
            share_over(HITCH_FRAME_TIME),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn milliseconds(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    #[test]
    fn frames_inside_the_first_second_are_ignored() {
        let mut timer = FrameTimer::new(true);
        timer.record(milliseconds(500), milliseconds(100));
        timer.record(Duration::from_millis(1500), milliseconds(10));

        assert_eq!(timer.samples, vec![milliseconds(10)]);
    }

    #[test]
    fn the_median_of_an_odd_count_is_the_middle_sample() {
        let mut timer = FrameTimer::new(true);
        for interval in [30, 10, 20] {
            timer.record(Duration::from_secs(2), milliseconds(interval));
        }

        let summary = timer.summary().expect("the timer is on and has samples");
        assert!(summary.contains("median 20.00 ms"));
    }

    #[test]
    fn the_median_of_an_even_count_averages_the_two_middle_samples() {
        let mut timer = FrameTimer::new(true);
        for interval in [10, 30, 20, 40] {
            timer.record(Duration::from_secs(2), milliseconds(interval));
        }

        let summary = timer.summary().expect("the timer is on and has samples");
        assert!(summary.contains("median 25.00 ms"));
    }

    #[test]
    fn the_slow_share_counts_frames_over_the_budget() {
        let mut timer = FrameTimer::new(true);
        for interval in [10, 10, 10, 20] {
            timer.record(Duration::from_secs(2), milliseconds(interval));
        }

        let summary = timer.summary().expect("the timer is on and has samples");
        assert!(summary.contains("over 16.67 ms 25.00%"));
    }

    #[test]
    fn a_hitch_is_a_frame_that_misses_a_whole_slot() {
        let mut timer = FrameTimer::new(true);
        for interval in [10, 10, 10, 30] {
            timer.record(Duration::from_secs(2), milliseconds(interval));
        }

        let summary = timer.summary().expect("the timer is on and has samples");
        assert!(summary.contains("over 25.00 ms 25.00%"));
    }

    #[test]
    fn a_disabled_timer_keeps_nothing() {
        let mut timer = FrameTimer::new(false);
        timer.record(Duration::from_secs(2), milliseconds(10));

        assert!(timer.summary().is_none());
    }
}
