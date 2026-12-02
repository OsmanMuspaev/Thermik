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

/// A median of one or two intervals says more about the sampling than about the frame rate.
const MIN_SAMPLES: usize = 3;

/// Collects frame intervals and prints a summary when the application ends.
pub(crate) struct FrameTimer {
    enabled: bool,
    samples: Vec<Duration>,
    /// Frames the loop asked for, whether or not they reached the display.
    attempted: u64,
    /// Frames that were actually presented.
    presented: u64,
}

impl FrameTimer {
    /// A timer that records only when `enabled`, which is how `THERMIK_BENCH` turns it on.
    pub(crate) fn new(enabled: bool) -> Self {
        Self {
            enabled,
            samples: Vec::new(),
            attempted: 0,
            presented: 0,
        }
    }

    /// Records one frame.
    ///
    /// `presented` says whether the frame reached the display; `interval` is the time since the
    /// previous presented frame, and `None` for the first one. An interval is kept only for a
    /// presented frame: the gap before a frame the surface refused measures the wait for a
    /// drawable, not the frame.
    pub(crate) fn record(
        &mut self,
        elapsed: Duration,
        presented: bool,
        interval: Option<Duration>,
    ) {
        if !self.enabled {
            return;
        }
        self.attempted += 1;
        if !presented {
            return;
        }
        self.presented += 1;
        let Some(interval) = interval else {
            return;
        };
        if elapsed < WARMUP || interval.is_zero() {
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
            None => println!("bench: {}", self.empty_reason()),
        }
    }

    /// Why no summary could be printed, in terms of what the run actually did.
    fn empty_reason(&self) -> String {
        if self.presented == 0 {
            format!(
                "no frame reached the display (presented 0 of {}); nothing measured",
                self.attempted
            )
        } else if self.samples.is_empty() {
            format!(
                "presented {} of {}, and every one fell inside the one-second warmup; \
                 nothing measured",
                self.presented, self.attempted
            )
        } else {
            format!(
                "presented {} of {}, but only {} interval(s) survived the warmup; nothing measured",
                self.presented,
                self.attempted,
                self.samples.len()
            )
        }
    }

    /// The summary line, or `None` when too few presented intervals survived.
    pub(crate) fn summary(&self) -> Option<String> {
        if !self.enabled || self.samples.len() < MIN_SAMPLES {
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

        let missing = self.attempted - self.presented;
        let note = match missing {
            0 => String::new(),
            1 => ", 1 frame not presented and left out".to_string(),
            count => format!(", {count} frames not presented and left out"),
        };

        Some(format!(
            "bench: presented {}/{}{}, median {:.2} ms ({:.1} fps), average {:.1} fps, \
             over {:.2} ms {:.2}%, over {:.2} ms {:.2}%",
            self.presented,
            self.attempted,
            note,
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

    /// A frame presented well after the warmup, with `interval` since the previous one.
    fn presented(timer: &mut FrameTimer, interval: Duration) {
        timer.record(Duration::from_secs(2), true, Some(interval));
    }

    #[test]
    fn frames_inside_the_first_second_are_ignored() {
        let mut timer = FrameTimer::new(true);
        timer.record(milliseconds(500), true, Some(milliseconds(100)));
        timer.record(Duration::from_millis(1500), true, Some(milliseconds(10)));

        assert_eq!(timer.samples, vec![milliseconds(10)]);
    }

    #[test]
    fn the_median_of_an_odd_count_is_the_middle_sample() {
        let mut timer = FrameTimer::new(true);
        for interval in [30, 10, 20] {
            presented(&mut timer, milliseconds(interval));
        }

        let summary = timer.summary().expect("the timer is on and has samples");
        assert!(summary.contains("median 20.00 ms"));
    }

    #[test]
    fn the_median_of_an_even_count_averages_the_two_middle_samples() {
        let mut timer = FrameTimer::new(true);
        for interval in [10, 30, 20, 40] {
            presented(&mut timer, milliseconds(interval));
        }

        let summary = timer.summary().expect("the timer is on and has samples");
        assert!(summary.contains("median 25.00 ms"));
    }

    #[test]
    fn the_slow_share_counts_frames_over_the_budget() {
        let mut timer = FrameTimer::new(true);
        for interval in [10, 10, 10, 20] {
            presented(&mut timer, milliseconds(interval));
        }

        let summary = timer.summary().expect("the timer is on and has samples");
        assert!(summary.contains("over 16.67 ms 25.00%"));
    }

    #[test]
    fn a_hitch_is_a_frame_that_misses_a_whole_slot() {
        let mut timer = FrameTimer::new(true);
        for interval in [10, 10, 10, 30] {
            presented(&mut timer, milliseconds(interval));
        }

        let summary = timer.summary().expect("the timer is on and has samples");
        assert!(summary.contains("over 25.00 ms 25.00%"));
    }

    #[test]
    fn a_disabled_timer_keeps_nothing() {
        let mut timer = FrameTimer::new(false);
        presented(&mut timer, milliseconds(10));

        assert!(timer.summary().is_none());
    }

    #[test]
    fn a_frame_that_was_not_presented_adds_no_sample() {
        let mut timer = FrameTimer::new(true);
        presented(&mut timer, milliseconds(10));
        timer.record(Duration::from_secs(2), false, Some(milliseconds(10)));
        presented(&mut timer, milliseconds(10));

        assert_eq!(timer.samples.len(), 2);
        assert_eq!(timer.attempted, 3);
        assert_eq!(timer.presented, 2);
    }

    #[test]
    fn the_summary_names_how_many_frames_reached_the_display() {
        let mut timer = FrameTimer::new(true);
        for _ in 0..3 {
            presented(&mut timer, milliseconds(16));
        }
        timer.record(Duration::from_secs(2), false, None);

        let summary = timer.summary().expect("three frames were presented");
        assert!(summary.contains("presented 3/4"), "{summary}");
        assert!(summary.contains("1 frame not presented"), "{summary}");
    }

    #[test]
    fn a_run_that_presented_nothing_says_so_instead_of_printing_a_median() {
        let mut timer = FrameTimer::new(true);
        for _ in 0..5 {
            timer.record(Duration::from_secs(2), false, None);
        }

        assert!(timer.summary().is_none());
        let reason = timer.empty_reason();
        assert!(reason.contains("presented 0 of 5"), "{reason}");
        assert!(reason.contains("nothing measured"), "{reason}");
    }

    #[test]
    fn a_run_that_only_presented_inside_the_warmup_says_so() {
        let mut timer = FrameTimer::new(true);
        timer.record(milliseconds(400), true, Some(milliseconds(16)));
        timer.record(milliseconds(700), true, Some(milliseconds(16)));

        assert!(timer.summary().is_none());
        let reason = timer.empty_reason();
        assert!(reason.contains("one-second warmup"), "{reason}");
        assert!(reason.contains("presented 2 of 2"), "{reason}");
    }

    #[test]
    fn two_presented_intervals_are_too_few_to_report() {
        let mut timer = FrameTimer::new(true);
        for interval in [10, 20] {
            presented(&mut timer, milliseconds(interval));
        }

        assert!(timer.summary().is_none());
        let reason = timer.empty_reason();
        assert!(reason.contains("presented 2 of 2"), "{reason}");
        assert!(reason.contains("only 2 interval"), "{reason}");
        assert!(reason.contains("nothing measured"), "{reason}");
    }
}
