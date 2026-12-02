//! A per-application ring buffer of automation decisions.

use std::collections::VecDeque;

/// How many recent decisions the panel keeps.
pub const DECISION_CAPACITY: usize = 8;

/// One automatic change, described in words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    /// Frame that first showed the change.
    pub frame: u64,
    /// Short class of decision: `quality`, `culling`, `instancing` or `lod`.
    pub feature: String,
    /// Why the engine acted.
    pub reason: String,
    /// State before the change.
    pub before: String,
    /// State after the change.
    pub after: String,
}

impl Decision {
    /// One line for the diagnostics panel.
    pub fn format(&self) -> String {
        format!(
            "f{} {}: {} ({} -> {})",
            self.frame, self.feature, self.reason, self.before, self.after
        )
    }
}

/// The last [`DECISION_CAPACITY`] decisions of one application.
///
/// Nothing here is global: the log belongs to the [`FrameStats`](crate::FrameStats) of one app.
#[derive(Clone, Debug, Default)]
pub struct DecisionLog {
    entries: VecDeque<Decision>,
}

impl DecisionLog {
    /// An empty log.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a decision, dropping the oldest one when the ring is full.
    pub fn push(&mut self, decision: Decision) {
        if self.entries.len() == DECISION_CAPACITY {
            self.entries.pop_front();
        }
        self.entries.push_back(decision);
    }

    /// The decisions still held, oldest first.
    pub fn entries(&self) -> &VecDeque<Decision> {
        &self.entries
    }

    /// Removes every decision, which is what manual mode needs.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Whether no decision has been recorded.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decision(frame: u64) -> Decision {
        Decision {
            frame,
            feature: "culling".to_string(),
            reason: "outside the camera frustum".to_string(),
            before: "1000 objects".to_string(),
            after: "680 objects".to_string(),
        }
    }

    #[test]
    fn a_decision_line_names_the_frame_feature_reason_and_states() {
        let line = decision(42).format();
        assert!(line.contains("f42"));
        assert!(line.contains("culling"));
        assert!(line.contains("outside the camera frustum"));
        assert!(line.contains("1000 objects -> 680 objects"));
    }

    #[test]
    fn the_log_drops_the_oldest_decision_when_full() {
        let mut log = DecisionLog::new();
        for frame in 0..(DECISION_CAPACITY + 3) {
            log.push(decision(frame as u64));
        }

        assert_eq!(log.entries().len(), DECISION_CAPACITY);
        assert_eq!(log.entries().front().map(|item| item.frame), Some(3));
        assert_eq!(
            log.entries().back().map(|item| item.frame),
            Some((DECISION_CAPACITY + 2) as u64)
        );
    }

    #[test]
    fn clearing_the_log_leaves_no_decisions() {
        let mut log = DecisionLog::new();
        log.push(decision(1));
        log.clear();
        assert!(log.is_empty());
    }

    #[test]
    fn two_logs_do_not_share_entries() {
        let mut first = DecisionLog::new();
        let second = DecisionLog::new();
        first.push(decision(1));

        assert!(!first.is_empty());
        assert!(second.is_empty());
    }
}
