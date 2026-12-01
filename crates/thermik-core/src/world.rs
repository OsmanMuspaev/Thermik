//! Component storage.
//!
//! This is deliberately the smallest thing that is still an ECS: entities are slots with a
//! generation, components live in one map per type, and a query is an iteration over live
//! entities with a lookup. The alternative — `hecs` or `bevy_ecs` — was rejected for M2 because
//! five component types and a linear scan per frame do not justify a dependency and an API to
//! wrap. See `docs/en/risks.md`, question 3.

use std::any::{Any, TypeId};
use std::collections::HashMap;

use crate::Entity;

/// Owns entities and their components.
#[derive(Default)]
pub struct World {
    slots: Vec<Slot>,
    free: Vec<u32>,
    storages: HashMap<TypeId, Box<dyn AnyStorage>>,
}

#[derive(Clone, Copy)]
struct Slot {
    generation: u32,
    alive: bool,
}

/// Type-erased view of one component map, so the world can hold them side by side.
trait AnyStorage {
    fn remove(&mut self, index: u32);
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

struct Storage<T> {
    values: HashMap<u32, T>,
}

impl<T> Default for Storage<T> {
    fn default() -> Self {
        Self {
            values: HashMap::new(),
        }
    }
}

impl<T: 'static> AnyStorage for Storage<T> {
    fn remove(&mut self, index: u32) {
        self.values.remove(&index);
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

impl World {
    /// Creates an empty world.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates an entity with no components.
    pub fn spawn(&mut self) -> Entity {
        match self.free.pop() {
            Some(index) => {
                let slot = &mut self.slots[index as usize];
                slot.alive = true;
                Entity::new(index, slot.generation)
            }
            None => {
                let index = self.slots.len() as u32;
                self.slots.push(Slot {
                    generation: 0,
                    alive: true,
                });
                Entity::new(index, 0)
            }
        }
    }

    /// Destroys an entity and every component it owns. Returns false for a stale handle.
    pub fn despawn(&mut self, entity: Entity) -> bool {
        if !self.is_alive(entity) {
            return false;
        }
        for storage in self.storages.values_mut() {
            storage.remove(entity.index());
        }
        let slot = &mut self.slots[entity.index() as usize];
        slot.alive = false;
        slot.generation = slot.generation.wrapping_add(1);
        self.free.push(entity.index());
        true
    }

    /// Whether the handle still names a live entity.
    pub fn is_alive(&self, entity: Entity) -> bool {
        self.slots
            .get(entity.index() as usize)
            .is_some_and(|slot| slot.alive && slot.generation == entity.generation())
    }

    /// Adds a component, replacing the previous value of the same type.
    ///
    /// Returns the replaced value, or `None` when there was none or the entity is not alive.
    pub fn insert<T: 'static>(&mut self, entity: Entity, value: T) -> Option<T> {
        if !self.is_alive(entity) {
            return None;
        }
        let storage = self
            .storages
            .entry(TypeId::of::<T>())
            .or_insert_with(|| Box::new(Storage::<T>::default()));
        // The map is keyed by TypeId, so the value behind it is always a Storage<T>.
        let storage = storage
            .as_any_mut()
            .downcast_mut::<Storage<T>>()
            .expect("component storage is keyed by its own type");
        storage.values.insert(entity.index(), value)
    }

    /// Borrows a component of type `T`.
    pub fn get<T: 'static>(&self, entity: Entity) -> Option<&T> {
        if !self.is_alive(entity) {
            return None;
        }
        let storage = self.storages.get(&TypeId::of::<T>())?;
        storage
            .as_any()
            .downcast_ref::<Storage<T>>()
            .expect("component storage is keyed by its own type")
            .values
            .get(&entity.index())
    }

    /// Mutably borrows a component of type `T`.
    pub fn get_mut<T: 'static>(&mut self, entity: Entity) -> Option<&mut T> {
        if !self.is_alive(entity) {
            return None;
        }
        let storage = self.storages.get_mut(&TypeId::of::<T>())?;
        storage
            .as_any_mut()
            .downcast_mut::<Storage<T>>()
            .expect("component storage is keyed by its own type")
            .values
            .get_mut(&entity.index())
    }

    /// Removes and returns a component of type `T`.
    pub fn remove<T: 'static>(&mut self, entity: Entity) -> Option<T> {
        if !self.is_alive(entity) {
            return None;
        }
        let storage = self.storages.get_mut(&TypeId::of::<T>())?;
        storage
            .as_any_mut()
            .downcast_mut::<Storage<T>>()
            .expect("component storage is keyed by its own type")
            .values
            .remove(&entity.index())
    }

    /// Whether the entity has a component of type `T`.
    pub fn has<T: 'static>(&self, entity: Entity) -> bool {
        self.get::<T>(entity).is_some()
    }

    /// Every live entity, in slot order.
    pub fn entities(&self) -> impl Iterator<Item = Entity> + '_ {
        self.slots
            .iter()
            .enumerate()
            .filter(|(_, slot)| slot.alive)
            .map(|(index, slot)| Entity::new(index as u32, slot.generation))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq)]
    struct Health(u32);

    #[test]
    fn components_are_read_back_per_entity() {
        let mut world = World::new();
        let first = world.spawn();
        let second = world.spawn();
        world.insert(first, Health(10));
        world.insert(second, Health(20));

        assert_eq!(world.get::<Health>(first), Some(&Health(10)));
        assert_eq!(world.get::<Health>(second), Some(&Health(20)));
        let empty = world.spawn();
        assert!(world.get::<Health>(empty).is_none());
    }

    #[test]
    fn despawning_removes_every_component() {
        let mut world = World::new();
        let entity = world.spawn();
        world.insert(entity, Health(10));
        world.insert(entity, 7_u32);

        assert!(world.despawn(entity));
        assert!(!world.is_alive(entity));
        assert!(world.get::<Health>(entity).is_none());
        assert!(world.get::<u32>(entity).is_none());
    }

    #[test]
    fn a_reused_slot_does_not_answer_to_the_old_handle() {
        let mut world = World::new();
        let old = world.spawn();
        world.despawn(old);
        let new = world.spawn();

        assert_eq!(old.index(), new.index());
        assert_ne!(old, new);
        assert!(!world.is_alive(old));
        world.insert(old, Health(1));
        assert!(world.get::<Health>(new).is_none());
    }

    #[test]
    fn a_component_can_be_replaced_and_removed() {
        let mut world = World::new();
        let entity = world.spawn();
        assert_eq!(world.insert(entity, Health(1)), None);
        assert_eq!(world.insert(entity, Health(2)), Some(Health(1)));
        assert_eq!(world.remove::<Health>(entity), Some(Health(2)));
        assert!(!world.has::<Health>(entity));
    }
}
