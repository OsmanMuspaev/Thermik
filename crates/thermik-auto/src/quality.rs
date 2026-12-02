//! Quality levels and the controller that moves between them.

/// Target frame rate when the application does not say otherwise.
pub const DEFAULT_TARGET_FPS: f32 = 60.0;

/// Starting steps, not measured optima: each step trades render size for shadow detail.
pub const QUALITY_LEVELS: [QualityLevel; 3] = [
    QualityLevel {
        frame_scale: 1.0,
        shadow_size: 2048,
    },
    QualityLevel {
        frame_scale: 0.85,
        shadow_size: 1024,
    },
    QualityLevel {
        frame_scale: 0.67,
        shadow_size: 512,
    },
];

/// A frame needs this much more than the budget before quality drops.
const SLOW_FACTOR: f64 = 1.15;

/// A frame needs this much slack before quality rises again.
const FAST_FACTOR: f64 = 0.75;

/// Consecutive decisions needed in each direction; one slow frame never changes the picture.
const SLOW_FRAMES: u32 = 30;
const FAST_FRAMES: u32 = 120;

/// A change needs time to show up in the frame-time window before another one is considered.
const COOLDOWN_FRAMES: u32 = 60;

/// One quality step: a render scale and a directional shadow-map budget.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QualityLevel {
    /// Fraction of the output size the scene renders at.
    pub frame_scale: f32,
    /// Side length of the square shadow map, in texels.
    pub shadow_size: u32,
}

/// What the application asks the controller to do.
#[derive(Clone, Debug, PartialEq)]
pub struct TuningSettings {
    /// Whether any automatic decision is allowed.
    pub enabled: bool,
    /// Target frame rate in frames per second; the unit is part of the field name.
    pub target_fps: f32,
}

impl Default for TuningSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            target_fps: DEFAULT_TARGET_FPS,
        }
    }
}

/// One change described in words a developer can act on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    /// Short class of decision, used for aggregation: `quality`, `culling`, `instancing`, `lod`.
    pub feature: String,
    /// Why the engine acted, in plain language.
    pub reason: String,
    /// State before the change.
    pub before: String,
    /// State after the change.
    pub after: String,
}

/// A quality step together with the reason it was taken.
#[derive(Clone, Debug, PartialEq)]
pub struct QualityDecision {
    /// The level to apply.
    pub level: QualityLevel,
    /// The human-readable change for the decision log.
    pub action: Action,
}

/// Moves between [`QUALITY_LEVELS`] using a median frame time and hysteresis.
pub struct QualityController {
    settings: TuningSettings,
    level_index: usize,
    slow_frames: u32,
    fast_frames: u32,
    cooldown_frames: u32,
}

impl QualityController {
    /// A controller at the highest quality level.
    pub fn new(settings: TuningSettings) -> Self {
        let target_fps = valid_target_fps(settings.target_fps);
        Self {
            settings: TuningSettings {
                target_fps,
                ..settings
            },
            level_index: 0,
            slow_frames: 0,
            fast_frames: 0,
            cooldown_frames: 0,
        }
    }

    /// The settings the controller actually uses, including a corrected target.
    pub fn settings(&self) -> &TuningSettings {
        &self.settings
    }

    /// The current quality level.
    pub fn level(&self) -> QualityLevel {
        QUALITY_LEVELS[self.level_index]
    }

    /// Records one measured median and returns a change when hysteresis allows one.
    ///
    /// `frame_ms` must come from a frame that reached the display and must already exclude the
    /// warmup second. Non-finite inputs are ignored rather than treated as slow frames.
    pub fn decide(&mut self, frame_ms: f64) -> Option<QualityDecision> {
        if !self.settings.enabled || !frame_ms.is_finite() || frame_ms <= 0.0 {
            return None;
        }
        if self.cooldown_frames > 0 {
            self.cooldown_frames -= 1;
            return None;
        }

        let budget_ms = 1000.0 / f64::from(self.settings.target_fps);
        if frame_ms > budget_ms * SLOW_FACTOR {
            self.slow_frames += 1;
            self.fast_frames = 0;
        } else if frame_ms < budget_ms * FAST_FACTOR {
            self.fast_frames += 1;
            self.slow_frames = 0;
        } else {
            self.slow_frames = 0;
            self.fast_frames = 0;
        }

        let previous_index = self.level_index;
        let next_index =
            if self.slow_frames >= SLOW_FRAMES && previous_index + 1 < QUALITY_LEVELS.len() {
                Some(previous_index + 1)
            } else if self.fast_frames >= FAST_FRAMES && previous_index > 0 {
                Some(previous_index - 1)
            } else {
                None
            };
        let next_index = next_index?;

        self.level_index = next_index;
        self.slow_frames = 0;
        self.fast_frames = 0;
        self.cooldown_frames = COOLDOWN_FRAMES;

        let before = QUALITY_LEVELS[previous_index];
        let after = QUALITY_LEVELS[next_index];
        let direction = if next_index > previous_index {
            "over"
        } else {
            "under"
        };
        let reason = format!(
            "median frame {frame_ms:.2} ms is {direction} the {budget_ms:.2} ms budget at \
             {:.1} fps; stepped to level {}",
            self.settings.target_fps,
            next_index + 1
        );
        Some(QualityDecision {
            level: after,
            action: Action {
                feature: "quality".to_string(),
                reason,
                before: quality_label(before),
                after: quality_label(after),
            },
        })
    }
}

fn valid_target_fps(target_fps: f32) -> f32 {
    if target_fps.is_finite() && target_fps > 0.0 {
        target_fps.clamp(1.0, 1000.0)
    } else {
        DEFAULT_TARGET_FPS
    }
}

fn quality_label(level: QualityLevel) -> String {
    format!(
        "scale {:.2}, shadow {}",
        level.frame_scale, level.shadow_size
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after_slow_frames(
        controller: &mut QualityController,
        frames: u32,
        frame_ms: f64,
    ) -> Option<QualityDecision> {
        let mut last = None;
        for _ in 0..frames {
            last = controller.decide(frame_ms);
        }
        last
    }

    #[test]
    fn the_controller_starts_at_full_quality_and_sixty_fps() {
        let controller = QualityController::new(TuningSettings::default());
        assert_eq!(controller.level(), QUALITY_LEVELS[0]);
        assert_eq!(controller.settings().target_fps, 60.0);
        assert!(controller.settings().enabled);
    }

    #[test]
    fn a_sustained_overrun_drops_the_render_scale_and_shadow_budget() {
        let mut controller = QualityController::new(TuningSettings::default());
        let decision = after_slow_frames(&mut controller, SLOW_FRAMES, 30.0)
            .expect("a sustained overrun steps down");

        assert_eq!(decision.level, QUALITY_LEVELS[1]);
        assert_eq!(decision.action.feature, "quality");
        assert!(decision.action.reason.contains("30.00 ms"));
        assert!(decision.action.reason.contains("16.67 ms budget"));
        assert_eq!(decision.action.before, "scale 1.00, shadow 2048");
        assert_eq!(decision.action.after, "scale 0.85, shadow 1024");
    }

    #[test]
    fn a_sustained_surplus_raises_quality_again() {
        let mut controller = QualityController::new(TuningSettings::default());
        after_slow_frames(&mut controller, SLOW_FRAMES, 30.0);
        for _ in 0..COOLDOWN_FRAMES {
            assert!(controller.decide(8.0).is_none());
        }
        let decision = after_slow_frames(&mut controller, FAST_FRAMES, 8.0)
            .expect("a sustained surplus steps up");

        assert_eq!(decision.level, QUALITY_LEVELS[0]);
        assert!(decision.action.reason.contains("under"));
    }

    #[test]
    fn quality_does_not_jitter_on_one_slow_frame() {
        let mut controller = QualityController::new(TuningSettings::default());
        for _ in 0..(SLOW_FRAMES * 3) {
            assert!(controller.decide(30.0).is_none());
            assert!(controller.decide(16.67).is_none());
        }
        assert_eq!(controller.level(), QUALITY_LEVELS[0]);
    }

    #[test]
    fn frames_inside_the_hysteresis_band_change_nothing() {
        let mut controller = QualityController::new(TuningSettings::default());
        for _ in 0..500 {
            assert!(controller.decide(17.5).is_none());
        }
        assert_eq!(controller.level(), QUALITY_LEVELS[0]);
    }

    #[test]
    fn a_disabled_controller_never_decides() {
        let settings = TuningSettings {
            enabled: false,
            target_fps: 60.0,
        };
        let mut controller = QualityController::new(settings);
        assert!(after_slow_frames(&mut controller, 1000, 40.0).is_none());
        assert_eq!(controller.level(), QUALITY_LEVELS[0]);
    }

    #[test]
    fn an_invalid_target_fps_falls_back_to_sixty() {
        let controller = QualityController::new(TuningSettings {
            enabled: true,
            target_fps: f32::NAN,
        });
        assert_eq!(controller.settings().target_fps, DEFAULT_TARGET_FPS);
    }
}
