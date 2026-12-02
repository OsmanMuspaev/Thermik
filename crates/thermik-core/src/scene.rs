//! The scene: entities, their hierarchy, their layers and their camera.

use std::fmt;

use glam::{Mat4, Quat};

use crate::{Camera, Entity, Time, Transform, World};

/// The model file a drawable came from, used by diagnostics to name repeated geometry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelName(pub String);

/// The entity's parent in the hierarchy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parent(pub Entity);

/// The entities directly below this one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Children(pub Vec<Entity>);

/// The world matrix computed from the entity's own transform and its ancestors'.
///
/// It is written by [`Scene::update_globals`] and is what the renderer reads; changing
/// [`Transform`] by hand does nothing on screen until the next update.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlobalTransform(pub Mat4);

/// Order in which an entity is drawn within its camera.
///
/// Higher layers are drawn later and therefore cover lower ones, which is what puts 2D elements
/// over a 3D world later. The ordering exists now so that the scene does not have to change when
/// the 2D path arrives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct DrawLayer(pub i16);

impl DrawLayer {
    /// The layer everything gets unless it asks otherwise.
    pub const DEFAULT: Self = Self(0);
}

/// Turns an entity around its own Y axis at a constant rate.
///
/// This is the one built-in motion in M2: enough for the example to show a model that is alive,
/// without inventing an update system before a game needs one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spin {
    /// Radians per second.
    pub radians_per_second: f32,
}

impl Spin {
    /// A spin at the given rate, in radians per second.
    pub fn new(radians_per_second: f32) -> Self {
        Self { radians_per_second }
    }
}

/// Whether an object may be drawn with simplified geometry.
///
/// The engine inserts this for every model so a hero object can opt out with `auto_lod(false)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AutoLod(pub bool);

impl Default for AutoLod {
    fn default() -> Self {
        Self(true)
    }
}

/// Why the scene cannot be shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneError {
    /// Nothing in the scene can see it.
    NoCamera,
}

impl fmt::Display for SceneError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoCamera => write!(
                formatter,
                "the scene has no camera, so there is nothing to show.\n\
                 What to do: add scene.add(camera())."
            ),
        }
    }
}

impl std::error::Error for SceneError {}

/// A world plus the bookkeeping the engine needs: roots, the active camera and global transforms.
pub struct Scene {
    world: World,
    roots: Vec<Entity>,
    camera: Option<Entity>,
}

impl Default for Scene {
    fn default() -> Self {
        Self::new()
    }
}

impl Scene {
    /// An empty scene with no camera.
    pub fn new() -> Self {
        Self {
            world: World::new(),
            roots: Vec::new(),
            camera: None,
        }
    }

    /// Creates an entity at the origin.
    pub fn spawn(&mut self) -> Entity {
        self.spawn_with_transform(Transform::IDENTITY)
    }

    /// Creates an entity with a local transform.
    pub fn spawn_with_transform(&mut self, transform: Transform) -> Entity {
        let entity = self.world.spawn();
        self.world.insert(entity, transform);
        self.roots.push(entity);
        entity
    }

    /// Adds a camera entity and makes it the active camera.
    ///
    /// The last camera added wins; several cameras and switching between them arrive when a game
    /// needs them.
    pub fn add_camera(&mut self, camera: Camera) -> Entity {
        let entity = self.world.spawn();
        self.world.insert(entity, camera);
        self.camera = Some(entity);
        entity
    }

    /// The active camera, or an actionable error when the scene has none.
    pub fn camera(&self) -> Result<&Camera, SceneError> {
        self.camera
            .and_then(|entity| self.world.get::<Camera>(entity))
            .ok_or(SceneError::NoCamera)
    }

    /// The active camera for input that turns it.
    pub fn camera_mut(&mut self) -> Option<&mut Camera> {
        let entity = self.camera?;
        self.world.get_mut::<Camera>(entity)
    }

    /// The entity that owns the active camera.
    pub fn camera_entity(&self) -> Option<Entity> {
        self.camera
    }

    /// Makes `child` a child of `parent`, keeping its local transform.
    ///
    /// A request that would form a cycle is ignored rather than reported: the hierarchy is
    /// engine bookkeeping, and a cycle would make the next update recurse forever.
    pub fn set_parent(&mut self, child: Entity, parent: Entity) {
        if child == parent || !self.world.is_alive(child) || !self.world.is_alive(parent) {
            return;
        }
        if self.is_descendant(parent, child) {
            return;
        }

        match self.world.get::<Parent>(child).map(|parent| parent.0) {
            Some(previous) => {
                if let Some(children) = self.world.get_mut::<Children>(previous) {
                    children.0.retain(|&existing| existing != child);
                }
            }
            None => self.roots.retain(|&root| root != child),
        }

        self.world.insert(child, Parent(parent));
        match self.world.get_mut::<Children>(parent) {
            Some(children) => {
                if !children.0.contains(&child) {
                    children.0.push(child);
                }
            }
            None => {
                self.world.insert(parent, Children(vec![child]));
            }
        }
    }

    /// Advances the scene by one frame: built-in motion, then global transforms.
    pub fn update(&mut self, time: &Time) {
        let spinning: Vec<(Entity, f32)> = self
            .world
            .entities()
            .filter_map(|entity| {
                self.world
                    .get::<Spin>(entity)
                    .map(|spin| (entity, spin.radians_per_second))
            })
            .collect();

        for (entity, radians_per_second) in spinning {
            if let Some(transform) = self.world.get_mut::<Transform>(entity) {
                let step = Quat::from_rotation_y(radians_per_second * time.delta);
                transform.rotation = step * transform.rotation;
            }
        }

        self.update_globals();
    }

    /// Recomputes every [`GlobalTransform`] from the local transforms.
    ///
    /// Called by [`Scene::update`]; call it directly after moving an entity by hand and before
    /// reading the result.
    pub fn update_globals(&mut self) {
        let roots = self.roots.clone();
        for root in roots {
            self.update_subtree(root, Mat4::IDENTITY);
        }
    }

    /// The component `T` of an entity.
    pub fn get<T: 'static>(&self, entity: Entity) -> Option<&T> {
        self.world.get::<T>(entity)
    }

    /// The component `T` of an entity, mutably.
    pub fn get_mut<T: 'static>(&mut self, entity: Entity) -> Option<&mut T> {
        self.world.get_mut::<T>(entity)
    }

    /// Adds or replaces a component on an entity.
    pub fn insert<T: 'static>(&mut self, entity: Entity, value: T) {
        self.world.insert(entity, value);
    }

    /// Every live entity in the scene.
    pub fn entities(&self) -> impl Iterator<Item = Entity> + '_ {
        self.world.entities()
    }

    fn update_subtree(&mut self, entity: Entity, parent: Mat4) {
        let local = self
            .world
            .get::<Transform>(entity)
            .map(Transform::matrix)
            .unwrap_or(Mat4::IDENTITY);
        let global = parent * local;
        self.world.insert(entity, GlobalTransform(global));

        let children = self
            .world
            .get::<Children>(entity)
            .map(|children| children.0.clone())
            .unwrap_or_default();
        for child in children {
            self.update_subtree(child, global);
        }
    }

    fn is_descendant(&self, entity: Entity, ancestor: Entity) -> bool {
        let mut current = Some(entity);
        while let Some(entity) = current {
            if entity == ancestor {
                return true;
            }
            current = self.world.get::<Parent>(entity).map(|parent| parent.0);
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    fn global_translation(scene: &Scene, entity: Entity) -> Vec3 {
        scene
            .get::<GlobalTransform>(entity)
            .expect("entity has a global transform")
            .0
            .w_axis
            .truncate()
    }

    #[test]
    fn a_child_inherits_its_parent_transform() {
        let mut scene = Scene::new();
        let parent = scene.spawn_with_transform(Transform::at(1.0, 0.0, 0.0));
        let child = scene.spawn_with_transform(Transform::at(0.0, 1.0, 0.0));
        scene.set_parent(child, parent);
        scene.update_globals();

        assert!((global_translation(&scene, child) - Vec3::new(1.0, 1.0, 0.0)).length() < 1e-5);
    }

    #[test]
    fn a_grandchild_accumulates_the_whole_chain() {
        let mut scene = Scene::new();
        let root = scene.spawn_with_transform(Transform::at(1.0, 0.0, 0.0));
        let middle = scene.spawn_with_transform(Transform::at(0.0, 2.0, 0.0));
        let leaf = scene.spawn_with_transform(Transform::at(0.0, 0.0, 3.0));
        scene.set_parent(middle, root);
        scene.set_parent(leaf, middle);
        scene.update_globals();

        assert!((global_translation(&scene, leaf) - Vec3::new(1.0, 2.0, 3.0)).length() < 1e-5);
    }

    #[test]
    fn reparenting_detaches_from_the_old_parent() {
        let mut scene = Scene::new();
        let first = scene.spawn_with_transform(Transform::at(1.0, 0.0, 0.0));
        let second = scene.spawn_with_transform(Transform::at(0.0, 4.0, 0.0));
        let child = scene.spawn();
        scene.set_parent(child, first);
        scene.set_parent(child, second);
        scene.update_globals();

        assert_eq!(
            scene
                .get::<Children>(first)
                .map(|children| children.0.len()),
            Some(0)
        );
        assert!((global_translation(&scene, child) - Vec3::new(0.0, 4.0, 0.0)).length() < 1e-5);
    }

    #[test]
    fn a_cycle_is_refused_instead_of_hanging_the_update() {
        let mut scene = Scene::new();
        let parent = scene.spawn();
        let child = scene.spawn();
        scene.set_parent(child, parent);
        scene.set_parent(parent, child);
        scene.update_globals();

        assert!(scene.get::<Parent>(parent).is_none());
    }

    #[test]
    fn spin_turns_the_entity_by_the_elapsed_time() {
        let mut scene = Scene::new();
        let entity = scene.spawn();
        // A quarter turn in one clamped step of a tenth of a second.
        scene.insert(entity, Spin::new(std::f32::consts::FRAC_PI_2 * 10.0));

        let mut time = Time::default();
        time.tick(0.1);
        scene.update(&time);

        let transform = scene.get::<Transform>(entity).expect("transform");
        let turned = transform.rotation * Vec3::Z;
        assert!((turned - Vec3::X).length() < 1e-5);
    }

    #[test]
    fn missing_camera_produces_an_actionable_error() {
        let scene = Scene::new();
        let message = scene.camera().expect_err("no camera").to_string();
        assert!(message.contains("no camera"));
        assert!(message.contains("so there is nothing to show"));
        assert!(message.contains("What to do: add scene.add(camera())"));
    }

    #[test]
    fn the_default_layer_is_zero() {
        assert_eq!(DrawLayer::default(), DrawLayer(0));
    }
}
