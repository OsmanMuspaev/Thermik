//! Advice built only from measured frame data.

use crate::stats::{FrameCounts, FrameStats};

/// One frame at 60 Hz, in milliseconds.
const TARGET_FRAME_MS: f64 = 1000.0 / 60.0;

/// Below this the scene is not spending enough draw calls to explain a slowdown.
const MANY_DRAW_CALLS: usize = 1000;

/// Below this culling and LOD are not worth mentioning.
const MANY_OBJECTS: usize = 2000;

/// The shader has eight point-light slots; half of them is already a real cost.
const MANY_POINT_LIGHTS: usize = 4;

/// Returns plain-language suggestions for what the numbers actually show.
///
/// With no measurements or no expensive pattern, the list is empty: the overlay must not show
/// advice it cannot support.
pub fn advice(stats: &FrameStats) -> Vec<String> {
    let mut lines = Vec::new();
    let counts = stats.counts();

    if let Some(suggestion) = instancing(stats, counts) {
        lines.push(suggestion);
    }
    if let Some(suggestion) = resolution(stats, counts) {
        lines.push(suggestion);
    }
    if let Some(suggestion) = point_lights(counts) {
        lines.push(suggestion);
    }
    if let Some(suggestion) = culling(counts) {
        lines.push(suggestion);
    }
    lines
}

fn instancing(stats: &FrameStats, counts: &FrameCounts) -> Option<String> {
    if counts.automation_enabled || counts.draw_call_count < MANY_DRAW_CALLS {
        return None;
    }
    let (name, objects) = stats
        .model_counts()
        .iter()
        .max_by_key(|(_, count)| **count)
        .filter(|(_, count)| **count >= 2)?;
    Some(format!(
        "{objects} objects use {name} and are drawn one by one while automation is off; \
         remove .manual() to instance them"
    ))
}

fn resolution(stats: &FrameStats, counts: &FrameCounts) -> Option<String> {
    let window = stats.frame_time();
    if window.is_empty() || (counts.frame_scale - 1.0).abs() > 0.01 {
        return None;
    }
    let median = window.median_ms();
    if median <= TARGET_FRAME_MS {
        return None;
    }
    Some(format!(
        "median frame {median:.2} ms over {:.1} ms at THERMIK_SCALE=1.0; try THERMIK_SCALE=0.67",
        TARGET_FRAME_MS
    ))
}

fn point_lights(counts: &FrameCounts) -> Option<String> {
    if counts.point_light_count < MANY_POINT_LIGHTS {
        return None;
    }
    Some(format!(
        "{} point lights are lit every frame; reduce their number if the frame is slow",
        counts.point_light_count
    ))
}

fn culling(counts: &FrameCounts) -> Option<String> {
    if counts.automation_enabled || counts.object_count < MANY_OBJECTS {
        return None;
    }
    Some(format!(
        "{} objects are submitted every frame with culling and LOD off; remove .manual()",
        counts.object_count
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::time::Duration;

    fn stats() -> FrameStats {
        let mut stats = FrameStats::new();
        let elapsed = Duration::from_secs(2);
        for ms in [17, 18, 16] {
            stats.record_frame(elapsed, Duration::from_millis(ms));
        }
        stats.set_counts(FrameCounts {
            frame_scale: 1.0,
            ..FrameCounts::default()
        });
        stats
    }

    #[test]
    fn empty_statistics_produce_no_advice() {
        assert!(advice(&FrameStats::new()).is_empty());
    }

    #[test]
    fn a_fast_frame_at_full_scale_produces_no_resolution_advice() {
        let mut stats = stats();
        stats.record_frame(Duration::from_secs(2), Duration::from_millis(8));
        assert!(advice(&stats)
            .iter()
            .all(|line| !line.contains("THERMIK_SCALE")));
    }

    #[test]
    fn a_slow_frame_at_full_scale_suggests_the_reduced_scale() {
        let mut stats = stats();
        for _ in 0..4 {
            stats.record_frame(Duration::from_secs(2), Duration::from_millis(30));
        }

        let lines = advice(&stats);
        assert!(lines.iter().any(|line| line.contains("THERMIK_SCALE=0.67")));
        assert!(lines.iter().any(|line| line.contains("30.00 ms")));
    }

    #[test]
    fn a_slow_frame_at_reduced_scale_does_not_repeat_the_advice() {
        let mut stats = stats();
        stats.record_frame(Duration::from_secs(2), Duration::from_millis(40));
        let mut counts = *stats.counts();
        counts.frame_scale = 0.67;
        stats.set_counts(counts);

        assert!(advice(&stats)
            .iter()
            .all(|line| !line.contains("THERMIK_SCALE=0.67")));
    }

    #[test]
    fn many_draw_calls_with_repeated_models_name_the_model() {
        let mut stats = stats();
        let mut counts = *stats.counts();
        counts.draw_call_count = 1200;
        stats.set_counts(counts);
        let mut models = HashMap::new();
        models.insert("tree.glb".to_string(), 40);
        models.insert("rock.glb".to_string(), 3);
        stats.set_model_counts(models);

        let lines = advice(&stats);
        assert!(lines
            .iter()
            .any(|line| line.contains("40 objects use tree.glb")));
        assert!(lines
            .iter()
            .any(|line| line.contains("remove .manual() to instance them")));
    }

    #[test]
    fn many_draw_calls_without_a_repeated_model_are_not_claimed_as_instancing() {
        let mut stats = stats();
        let mut counts = *stats.counts();
        counts.draw_call_count = 1200;
        stats.set_counts(counts);

        assert!(advice(&stats)
            .iter()
            .all(|line| !line.contains("instancing")));
    }

    #[test]
    fn point_light_advice_carries_the_real_counter() {
        let mut stats = stats();
        let mut counts = *stats.counts();
        counts.point_light_count = 7;
        stats.set_counts(counts);

        let lines = advice(&stats);
        assert!(lines.iter().any(|line| line.contains("7 point lights")));
    }

    #[test]
    fn few_point_lights_produce_no_advice() {
        let mut stats = stats();
        let mut counts = *stats.counts();
        counts.point_light_count = 2;
        stats.set_counts(counts);

        assert!(advice(&stats)
            .iter()
            .all(|line| !line.contains("point lights")));
    }

    #[test]
    fn object_count_advice_mentions_the_measured_number() {
        let mut stats = stats();
        let mut counts = *stats.counts();
        counts.object_count = 5000;
        stats.set_counts(counts);

        let lines = advice(&stats);
        assert!(lines.iter().any(|line| line.contains("5000 objects")));
        assert!(lines.iter().any(|line| line.contains("remove .manual()")));
    }

    #[test]
    fn enabled_automation_does_not_advise_turning_itself_on() {
        let mut stats = stats();
        let mut counts = *stats.counts();
        counts.draw_call_count = 3000;
        counts.object_count = 5000;
        counts.automation_enabled = true;
        stats.set_counts(counts);
        let mut models = HashMap::new();
        models.insert("tree.glb".to_string(), 40);
        stats.set_model_counts(models);

        let lines = advice(&stats).join("\n");
        assert!(!lines.contains(".manual()"));
    }
}
