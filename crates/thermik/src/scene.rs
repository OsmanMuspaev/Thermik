//! What `scene.add(...)` accepts, and how a loaded model becomes scene entities.

use thermik_assets::Model;
use thermik_core::{AutoLod, Camera, DrawLayer, Entity, MeshInstance, Scene, Spin, Transform};

/// The scene being described inside [`App::scene`](crate::App::scene).
///
/// Models are recorded here and loaded once the window exists, so the closure cannot fail; a
/// missing file is reported by [`App::run`](crate::App::run) with the path that was searched.
pub struct SceneBuilder {
    pub(crate) scene: Scene,
    pub(crate) models: Vec<(Entity, ModelSpec)>,
}

impl SceneBuilder {
    pub(crate) fn new() -> Self {
        Self {
            scene: Scene::new(),
            models: Vec::new(),
        }
    }

    /// Adds an item to the scene and returns the entity that represents it.
    pub fn add(&mut self, item: impl IntoSceneItem) -> Entity {
        item.add_to(self)
    }
}

/// Something that can be added to a scene with [`SceneBuilder::add`].
///
/// Implemented for [`ModelSpec`] and [`CameraSpec`]; the engine adds more kinds as they appear.
pub trait IntoSceneItem {
    /// Adds the item and returns its entity.
    fn add_to(self, scene: &mut SceneBuilder) -> Entity;
}

/// A model to load, as written by [`model`].
pub struct ModelSpec {
    pub(crate) path: String,
    pub(crate) spin: Option<f32>,
    pub(crate) layer: i16,
    /// Position in world units.
    pub(crate) placement: [f32; 3],
    /// Uniform size multiplier.
    pub(crate) scale: f32,
    /// Turn around the model's own Y axis, in radians.
    pub(crate) rotation_y: f32,
    /// Whether automatic LOD may simplify this model.
    pub(crate) auto_lod: bool,
}

/// A model file, resolved against the example assets directory.
///
/// The path may also be absolute, which is how an application points at its own files.
pub fn model(path: &str) -> ModelSpec {
    ModelSpec {
        path: path.to_string(),
        spin: None,
        layer: DrawLayer::DEFAULT.0,
        placement: [0.0; 3],
        scale: 1.0,
        rotation_y: 0.0,
        auto_lod: true,
    }
}

impl ModelSpec {
    /// Turns the model around its Y axis, in radians per second.
    pub fn spin(mut self, radians_per_second: f32) -> Self {
        self.spin = Some(radians_per_second);
        self
    }

    /// Draws the model on a layer; higher layers cover lower ones.
    pub fn layer(mut self, layer: i16) -> Self {
        self.layer = layer;
        self
    }

    /// Places the model's origin at a point in world units.
    pub fn at(mut self, x: f32, y: f32, z: f32) -> Self {
        self.placement = [x, y, z];
        self
    }

    /// Scales the model uniformly; one is its size in the file.
    pub fn scale(mut self, factor: f32) -> Self {
        self.scale = factor;
        self
    }

    /// Turns the model around its Y axis, in radians.
    ///
    /// The turn is part of the placement; [`ModelSpec::spin`] adds motion on top of it.
    pub fn rotate_y(mut self, radians: f32) -> Self {
        self.rotation_y = radians;
        self
    }

    /// Keeps this model at full detail even when automatic LOD would simplify it.
    ///
    /// Use it for a hero object whose silhouette must never change.
    pub fn auto_lod(mut self, enabled: bool) -> Self {
        self.auto_lod = enabled;
        self
    }
}

impl IntoSceneItem for ModelSpec {
    fn add_to(self, builder: &mut SceneBuilder) -> Entity {
        let placement = Transform::at(self.placement[0], self.placement[1], self.placement[2])
            .scaled(self.scale)
            .rotated_y(self.rotation_y);
        let root = builder.scene.spawn_with_transform(placement);
        if let Some(radians_per_second) = self.spin {
            builder.scene.insert(root, Spin::new(radians_per_second));
        }
        builder.models.push((root, self));
        root
    }
}

/// A camera, as written by [`camera`].
pub struct CameraSpec {
    pub(crate) camera: Camera,
}

/// The scene's camera, looking at the origin.
pub fn camera() -> CameraSpec {
    CameraSpec {
        camera: Camera::new(),
    }
}

impl CameraSpec {
    /// Places the camera at an eye position, looking at the origin.
    pub fn at(mut self, x: f32, y: f32, z: f32) -> Self {
        self.camera = self.camera.at(x, y, z);
        self
    }
}

impl IntoSceneItem for CameraSpec {
    fn add_to(self, builder: &mut SceneBuilder) -> Entity {
        builder.scene.add_camera(self.camera)
    }
}

/// Spawns the model's nodes under `root`, one entity per drawable primitive.
///
/// A node with several primitives gets one entity per primitive as a child of the node, because
/// one entity carries one mesh and one material.
pub(crate) fn attach_model(
    scene: &mut Scene,
    root: Entity,
    model: &Model,
    layer: i16,
    name: &str,
    auto_lod: bool,
) {
    let mut node_entities = Vec::with_capacity(model.nodes.len());
    for node in &model.nodes {
        let entity = scene.spawn_with_transform(node.transform);
        node_entities.push(entity);

        for &(mesh, material) in &node.meshes {
            let drawable = scene.spawn_with_transform(Transform::IDENTITY);
            scene.insert(drawable, DrawLayer(layer));
            scene.insert(drawable, thermik_core::ModelName(name.to_string()));
            scene.insert(drawable, AutoLod(auto_lod));
            scene.insert(drawable, MeshInstance { mesh, material });
            scene.set_parent(drawable, entity);
        }
    }

    for (index, node) in model.nodes.iter().enumerate() {
        for &child in &node.children {
            if let Some(&child_entity) = node_entities.get(child) {
                scene.set_parent(child_entity, node_entities[index]);
            }
        }
    }
    for &root_index in &model.roots {
        if let Some(&entity) = node_entities.get(root_index) {
            scene.set_parent(entity, root);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use thermik_assets::ModelNode;
    use thermik_core::{GlobalTransform, MaterialId, MeshId};

    fn two_node_model() -> Model {
        Model {
            nodes: vec![
                ModelNode {
                    name: "root".to_string(),
                    transform: Transform::IDENTITY,
                    meshes: Vec::new(),
                    children: vec![1],
                },
                ModelNode {
                    name: "cube".to_string(),
                    transform: Transform::at(1.0, 2.0, 3.0),
                    meshes: vec![(MeshId(0), MaterialId(0))],
                    children: Vec::new(),
                },
            ],
            roots: vec![0],
        }
    }

    #[test]
    fn a_model_becomes_one_entity_per_drawable_with_its_layer() {
        let mut scene = Scene::new();
        let root = scene.spawn();
        attach_model(&mut scene, root, &two_node_model(), 4, "test.glb", true);
        scene.update_globals();

        let drawables: Vec<Entity> = scene
            .entities()
            .filter(|entity| scene.get::<MeshInstance>(*entity).is_some())
            .collect();
        assert_eq!(drawables.len(), 1);
        assert_eq!(scene.get::<DrawLayer>(drawables[0]), Some(&DrawLayer(4)));
        assert_eq!(
            scene
                .get::<MeshInstance>(drawables[0])
                .map(|instance| instance.mesh),
            Some(MeshId(0))
        );
        let transform = scene.get::<GlobalTransform>(drawables[0]).expect("global");
        let translation = transform.0.w_axis;
        assert!((translation.x - 1.0).abs() < 1e-5);
        assert!((translation.y - 2.0).abs() < 1e-5);
        assert!((translation.z - 3.0).abs() < 1e-5);
    }

    #[test]
    fn placement_reaches_the_root_transform() {
        let mut builder = SceneBuilder::new();
        let entity = builder.add(
            model("cube.glb")
                .at(1.0, 2.0, 3.0)
                .scale(2.0)
                .rotate_y(std::f32::consts::FRAC_PI_2),
        );

        let transform = builder
            .scene
            .get::<Transform>(entity)
            .expect("the root carries the placement");
        assert!((transform.translation.x - 1.0).abs() < 1e-5);
        assert!((transform.translation.y - 2.0).abs() < 1e-5);
        assert!((transform.translation.z - 3.0).abs() < 1e-5);
        assert!((transform.scale.x - 2.0).abs() < 1e-5);
        assert!((transform.scale.y - 2.0).abs() < 1e-5);
        let half_turn = std::f32::consts::FRAC_1_SQRT_2;
        assert!((transform.rotation.y - half_turn).abs() < 1e-5);
        assert!((transform.rotation.w - half_turn).abs() < 1e-5);
    }

    #[test]
    fn an_auto_lod_override_reaches_every_drawable() {
        let mut scene = Scene::new();
        let root = scene.spawn();
        attach_model(&mut scene, root, &two_node_model(), 0, "test.glb", false);

        let drawables = scene
            .entities()
            .filter(|entity| scene.get::<MeshInstance>(*entity).is_some())
            .collect::<Vec<_>>();
        assert_eq!(drawables.len(), 1);
        assert_eq!(scene.get::<AutoLod>(drawables[0]), Some(&AutoLod(false)));
    }

    #[test]
    fn a_model_root_is_parented_to_the_entity_that_spins_it() {
        let mut scene = Scene::new();
        let root = scene.spawn();
        attach_model(&mut scene, root, &two_node_model(), 0, "test.glb", true);
        scene.update_globals();

        let model_root = scene
            .entities()
            .find(|entity| {
                scene
                    .get::<thermik_core::Parent>(*entity)
                    .map(|parent| parent.0)
                    == Some(root)
            })
            .expect("a model node is attached to the spin root");
        assert!(scene.get::<GlobalTransform>(model_root).is_some());
    }
}
