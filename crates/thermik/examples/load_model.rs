//! A model from a glTF file, turning, with an orbit camera.
//!
//! Run with `cargo run --example load_model`. Drag with the left button to turn the camera, use
//! the wheel to move closer or further, and the arrow keys to turn it without the mouse.

use thermik::prelude::*;

fn main() -> thermik::Result<()> {
    App::new()
        .window("Load model", 1280, 720)
        .scene(|scene| {
            scene.add(model("cube.glb").spin(0.6));
            scene.add(camera().at(0.0, 2.0, 5.0));
        })
        .run()
}
