//! Turns one [`FrameStats`] into the plain text shown by the overlay.

use crate::advice::advice;
use crate::stats::{FrameStage, FrameStats, SampleWindow};

fn timing_line(label: &str, window: &SampleWindow, source: Option<&str>) -> String {
    if window.is_empty() {
        match source {
            Some(source) => format!("{label:<9} no samples yet [{source}]"),
            None => format!("{label:<9} no samples yet"),
        }
    } else {
        match source {
            Some(source) => format!(
                "{label:<9} median {:>7.3} ms  max {:>7.3} ms  {source}",
                window.median_ms(),
                window.max_ms()
            ),
            None => format!(
                "{label:<9} median {:>7.3} ms  max {:>7.3} ms",
                window.median_ms(),
                window.max_ms()
            ),
        }
    }
}

/// The lines of the diagnostics panel, in display order.
///
/// Every duration carries its unit and, for a pass, the source that measured it. The panel never
/// prints a number whose origin it cannot name.
pub fn lines(stats: &FrameStats) -> Vec<String> {
    let mut result = Vec::new();
    result.push("thermik diagnostics  F3 to close".to_string());

    for stage in FrameStage::ALL {
        result.push(timing_line(stage.label(), stats.stage(stage), None));
    }
    result.push(timing_line("frame", stats.frame_time(), None));
    for pass in stats.passes() {
        result.push(timing_line(
            pass.name,
            &pass.window,
            Some(pass.source.label()),
        ));
    }

    let counts = stats.counts();
    result.push(format!("draw calls     {}", counts.draw_call_count));
    result.push(format!("objects        {}", counts.object_count));
    result.push(format!("triangles      {}", counts.triangle_count));
    result.push(format!("point lights   {}", counts.point_light_count));
    result.push(format!(
        "render {}x{}  output {}x{}",
        counts.render_width, counts.render_height, counts.output_width, counts.output_height
    ));
    let mode = if counts.automation_enabled {
        "auto"
    } else {
        "manual"
    };
    result.push(format!(
        "automation {mode}  target {:.1} fps  scale {:.2}  shadow {}",
        counts.target_fps, counts.frame_scale, counts.shadow_size
    ));
    result.push(format!(
        "culled {}  instanced {} in {} calls  lod simplified {}",
        counts.culled_object_count,
        counts.instanced_object_count,
        counts.batch_count,
        counts.simplified_object_count
    ));
    if counts.automation_enabled {
        result.push("decisions:".to_string());
        if stats.decisions().is_empty() {
            result.push("  none yet".to_string());
        } else {
            for decision in stats.decisions().entries() {
                result.push(format!("  {}", decision.format()));
            }
        }
    }

    for suggestion in advice(stats) {
        result.push(format!("> {suggestion}"));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stats::{FrameCounts, TimingSource};
    use crate::Decision;
    use std::time::Duration;

    fn populated() -> FrameStats {
        let mut stats = FrameStats::new();
        let elapsed = Duration::from_secs(2);
        for ms in [12, 14, 16] {
            stats.record_frame(elapsed, Duration::from_millis(ms));
            stats.record_stage(elapsed, FrameStage::Input, Duration::from_millis(ms / 2));
        }
        stats.record_pass(
            elapsed,
            "shadow",
            TimingSource::GpuTimestamp,
            Duration::from_micros(300),
        );
        stats.record_pass(
            elapsed,
            "scene",
            TimingSource::CpuEncode,
            Duration::from_micros(900),
        );
        stats.set_counts(FrameCounts {
            draw_call_count: 42,
            object_count: 7,
            triangle_count: 900,
            point_light_count: 3,
            automation_enabled: true,
            target_fps: 60.0,
            frame_scale: 1.0,
            shadow_size: 2048,
            culled_object_count: 10,
            instanced_object_count: 6,
            batch_count: 2,
            simplified_object_count: 1,
            render_width: 1280,
            render_height: 720,
            output_width: 1280,
            output_height: 720,
        });
        stats
    }

    #[test]
    fn every_stage_and_pass_has_a_unit_and_the_pass_has_a_source() {
        let text = lines(&populated()).join("\n");
        for stage in FrameStage::ALL {
            assert!(
                text.contains(stage.label()),
                "missing stage {}",
                stage.label()
            );
        }
        assert!(text.contains("ms"));
        assert!(text.contains("shadow"));
        assert!(text.contains("gpu"));
        assert!(text.contains("scene"));
        assert!(text.contains("cpu encode"));
    }

    #[test]
    fn counters_and_automation_state_are_always_present() {
        let text = lines(&FrameStats::new()).join("\n");
        assert!(text.contains("draw calls     0"));
        assert!(text.contains("objects        0"));
        assert!(text.contains("triangles      0"));
        assert!(text.contains("automation manual"));
        assert!(text.contains("target"));
        assert!(text.contains("shadow"));
    }

    #[test]
    fn auto_mode_shows_recent_decisions_and_manual_mode_does_not() {
        let mut stats = populated();
        stats.record_decision(Decision {
            frame: 7,
            feature: "quality".to_string(),
            reason: "median frame 28.40 ms over the budget".to_string(),
            before: "scale 1.00, shadow 2048".to_string(),
            after: "scale 0.85, shadow 1024".to_string(),
        });
        let auto = lines(&stats).join("\n");
        assert!(auto.contains("automation auto"));
        assert!(auto.contains("f7 quality"));
        assert!(auto.contains("scale 1.00, shadow 2048 -> scale 0.85, shadow 1024"));

        let mut counts = *stats.counts();
        counts.automation_enabled = false;
        stats.set_counts(counts);
        let manual = lines(&stats).join("\n");
        assert!(manual.contains("automation manual"));
        assert!(!manual.contains("decisions:"));
    }

    #[test]
    fn an_empty_window_says_so_instead_of_printing_zero_milliseconds() {
        let text = lines(&FrameStats::new()).join("\n");
        assert!(text.contains("no samples yet"));
    }

    #[test]
    fn advice_is_marked_as_advice_and_comes_from_the_data() {
        let mut stats = populated();
        let mut counts = *stats.counts();
        counts.point_light_count = 6;
        stats.set_counts(counts);

        let text = lines(&stats).join("\n");
        assert!(text.contains("> 6 point lights"));
    }

    #[test]
    fn a_fresh_panel_has_no_advice_lines() {
        let text = lines(&FrameStats::new()).join("\n");
        assert!(!text.contains('>'));
    }
}
