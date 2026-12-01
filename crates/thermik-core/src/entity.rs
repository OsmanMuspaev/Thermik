//! Entity handles: a slot index plus a generation, so a stale handle never names a new entity.

/// A handle to one entity in a [`World`](crate::World).
///
/// The generation is bumped when the slot is reused, so a handle kept after despawn resolves to
/// nothing instead of silently pointing at whatever took the slot next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Entity {
    index: u32,
    generation: u32,
}

impl Entity {
    pub(crate) fn new(index: u32, generation: u32) -> Self {
        Self { index, generation }
    }

    /// Position of the entity's slot. Stable for the lifetime of the entity.
    pub fn index(self) -> u32 {
        self.index
    }

    pub(crate) fn generation(self) -> u32 {
        self.generation
    }
}
