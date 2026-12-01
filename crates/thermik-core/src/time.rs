//! Frame timing, shared by the scene update and anything that moves.

/// The clock one frame sees.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Time {
    /// Seconds since the previous frame, clamped to [`Time::MAX_STEP`].
    pub delta: f32,
    /// Seconds since the application started.
    pub elapsed: f32,
    /// Frames presented so far.
    pub frame: u64,
}

impl Time {
    /// Longest step a frame may report.
    ///
    /// A stalled window returns with a gap of seconds; feeding that to rotation or physics makes
    /// everything jump. Clamping keeps the motion continuous at the price of running slower than
    /// real time during a stall, which is the lesser surprise.
    pub const MAX_STEP: f32 = 0.1;

    /// Advances the clock by `delta_seconds`, clamped to a usable step.
    pub fn tick(&mut self, delta_seconds: f32) {
        let delta = delta_seconds.clamp(0.0, Self::MAX_STEP);
        self.delta = delta;
        self.elapsed += delta;
        self.frame += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_stall_is_clamped_to_a_usable_step() {
        let mut time = Time::default();
        time.tick(5.0);
        assert_eq!(time.delta, Time::MAX_STEP);
        assert_eq!(time.elapsed, Time::MAX_STEP);
        assert_eq!(time.frame, 1);
    }

    #[test]
    fn a_negative_step_does_not_run_time_backwards() {
        let mut time = Time::default();
        time.tick(-1.0);
        assert_eq!(time.delta, 0.0);
        assert_eq!(time.elapsed, 0.0);
    }
}
