//! Light sources, as written inside [`App::scene`](crate::App::scene).

use thermik_core::{DirectionalLight, Entity, PointLight};

use crate::scene::{IntoSceneItem, SceneBuilder};

/// The scene's directional light, as written by [`sun`].
pub struct SunSpec {
    light: DirectionalLight,
}

/// A directional light: parallel rays from one direction, like the sun.
///
/// A scene that declares no light at all receives one with the default direction, colour and
/// intensity, so a model is never invisible. Declaring a sun replaces that default.
pub fn sun() -> SunSpec {
    SunSpec {
        light: DirectionalLight::new(),
    }
}

impl SunSpec {
    /// Points the light along a direction, toward the scene.
    pub fn direction(mut self, x: f32, y: f32, z: f32) -> Self {
        self.light = self.light.direction(x, y, z);
        self
    }

    /// Sets the linear RGB colour.
    pub fn color(mut self, r: f32, g: f32, b: f32) -> Self {
        self.light = self.light.color(r, g, b);
        self
    }

    /// Sets the brightness multiplier.
    pub fn intensity(mut self, intensity: f32) -> Self {
        self.light = self.light.intensity(intensity);
        self
    }
}

impl IntoSceneItem for SunSpec {
    fn add_to(self, builder: &mut SceneBuilder) -> Entity {
        let entity = builder.scene.spawn();
        builder.scene.insert(entity, self.light);
        entity
    }
}

/// A point light, as written by [`point`].
pub struct PointSpec {
    light: PointLight,
}

/// A point light: a small source at a position, fading to nothing at its radius.
pub fn point() -> PointSpec {
    PointSpec {
        light: PointLight::new(),
    }
}

impl PointSpec {
    /// Places the light at a position in world units.
    pub fn at(mut self, x: f32, y: f32, z: f32) -> Self {
        self.light = self.light.at(x, y, z);
        self
    }

    /// Sets the linear RGB colour.
    pub fn color(mut self, r: f32, g: f32, b: f32) -> Self {
        self.light = self.light.color(r, g, b);
        self
    }

    /// Sets the brightness multiplier before the distance falloff.
    pub fn intensity(mut self, intensity: f32) -> Self {
        self.light = self.light.intensity(intensity);
        self
    }

    /// Sets the distance at which the light reaches zero, in world units.
    pub fn radius(mut self, radius: f32) -> Self {
        self.light = self.light.radius(radius);
        self
    }
}

impl IntoSceneItem for PointSpec {
    fn add_to(self, builder: &mut SceneBuilder) -> Entity {
        let entity = builder.scene.spawn();
        builder.scene.insert(entity, self.light);
        entity
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::SceneBuilder;

    #[test]
    fn a_sun_becomes_a_directional_light_entity() {
        let mut builder = SceneBuilder::new();
        let entity = builder.add(sun().direction(0.0, -1.0, 0.0).intensity(2.0));

        let light = builder
            .scene
            .get::<DirectionalLight>(entity)
            .expect("the sun is in the scene");
        assert!((light.direction.x).abs() < 1e-5);
        assert!((light.direction.y + 1.0).abs() < 1e-5);
        assert!((light.direction.z).abs() < 1e-5);
        assert_eq!(light.intensity, 2.0);
    }

    #[test]
    fn a_point_light_keeps_its_place_and_reach() {
        let mut builder = SceneBuilder::new();
        let entity = builder.add(point().at(1.0, 2.0, 3.0).radius(4.0));

        let light = builder
            .scene
            .get::<PointLight>(entity)
            .expect("the point light is in the scene");
        assert!((light.position.x - 1.0).abs() < 1e-5);
        assert!((light.position.y - 2.0).abs() < 1e-5);
        assert!((light.position.z - 3.0).abs() < 1e-5);
        assert_eq!(light.radius, 4.0);
    }
}
