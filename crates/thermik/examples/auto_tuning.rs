//! The reference scene for automatic tuning: many identical objects, some behind the camera,
//! some far away, a floor and a sun. By default the engine decides how to draw it.
//!
//! Set `THERMIK_MANUAL=1` to turn every automatic decision off. Set `THERMIK_OBJECT_COUNT` to
//! change the load, `THERMIK_FRAMES` to close the window after a number of frames and
//! `THERMIK_BENCH=1` to print the frame-time summary.

use thermik::prelude::*;

/// Enough repeated geometry that manual mode misses a 60 Hz budget on the reference machine.
const DEFAULT_OBJECT_COUNT: usize = 3000;

fn main() -> thermik::Result<()> {
    let object_count = std::env::var("THERMIK_OBJECT_COUNT")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|&count| count > 0)
        .unwrap_or(DEFAULT_OBJECT_COUNT);
    let manual = std::env::var_os("THERMIK_MANUAL").is_some();

    let mut app = App::new().window("Auto tuning", 1280, 720);
    if manual {
        app = app.manual();
    }
    app.scene(|scene| {
        scene.add(model("floor.gltf").scale(30.0));
        for index in 0..object_count {
            let column = (index % 24) as f32;
            let row = (index / 24) as f32;
            let x = (column - 11.5) * 0.85;
            // Every seventeenth object sits behind the camera and must be culled.
            let z = if index % 17 == 0 {
                14.0 + (index % 5) as f32
            } else {
                -2.0 - row * 1.7
            };
            let y = 0.45 + (index % 3) as f32 * 0.04;
            let scale = 0.34 + (index % 4) as f32 * 0.02;
            scene.add(
                model("gloss_torus.gltf")
                    .at(x, y, z)
                    .scale(scale)
                    .rotate_y(index as f32 * 0.013),
            );
        }
        scene.add(light::sun().direction(-0.4, -1.0, -0.5).intensity(3.0));
        scene.add(camera().at(0.0, 5.5, 12.0));
    })
    .run()
}
