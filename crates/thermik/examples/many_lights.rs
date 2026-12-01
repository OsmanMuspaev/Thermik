//! The reference scene for light and materials: several shapes, three materials, one sun and
//! three point lights, with a floor that shows the shadows.
//!
//! Run with `cargo run --example many_lights`. Drag with the left button to orbit the camera, use
//! the wheel to move closer or further, and the arrow keys to turn it without the mouse.
//!
//! Set `THERMIK_FRAMES` to close the window after that many frames, which makes the scene
//! checkable without a person watching it.

use thermik::prelude::*;

fn main() -> thermik::Result<()> {
    App::new()
        .window("Many lights", 1280, 720)
        .scene(|scene| {
            scene.add(model("floor.gltf"));
            scene.add(model("metal_sphere.gltf").at(-1.6, 0.5, 0.2));
            scene.add(model("plastic_cube.gltf").at(0.2, 0.5, 0.6).rotate_y(0.5));
            scene.add(model("gloss_torus.gltf").at(1.7, 0.15, -0.2).rotate_y(0.4));

            scene.add(light::sun().direction(-0.45, -1.0, -0.55).intensity(3.0));
            scene.add(
                light::point()
                    .at(-2.4, 1.8, 1.6)
                    .color(1.0, 0.45, 0.15)
                    .intensity(14.0)
                    .radius(7.0),
            );
            scene.add(
                light::point()
                    .at(2.6, 2.0, 1.0)
                    .color(0.15, 0.45, 1.0)
                    .intensity(14.0)
                    .radius(7.0),
            );
            scene.add(
                light::point()
                    .at(0.0, 1.1, -2.0)
                    .color(1.0, 0.60, 0.90)
                    .intensity(9.0)
                    .radius(5.0),
            );

            scene.add(camera().at(0.0, 3.4, 6.8));
        })
        .run()
}
