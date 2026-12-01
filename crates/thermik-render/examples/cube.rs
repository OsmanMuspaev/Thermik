//! A window with a spinning cube and an orbit camera.
//!
//! Run with `cargo run --example cube`. Drag with the left button to turn the camera, use the
//! wheel to move closer or further, and the arrow keys to turn it without the mouse. `Escape`
//! closes the window.
//!
//! Set `THERMIK_FRAMES` to a number to close the window after that many frames, which makes the
//! example checkable without a person watching it.

use std::process::ExitCode;
use std::time::Instant;

use glam::Mat4;
use thermik_platform::{Control, Event, KeyCode, MouseButton, WindowOptions};
use thermik_render::{OrbitCamera, Renderer};

/// Radians of camera turn per pixel of mouse movement.
const ORBIT_PER_PIXEL: f32 = 0.01;

/// Radians of camera turn per arrow key press.
const ORBIT_PER_KEY: f32 = 0.08;

struct App {
    renderer: Renderer,
    camera: OrbitCamera,
    started: Instant,
    cursor: Option<(f64, f64)>,
    dragging: bool,
    frames: u64,
    frame_limit: Option<u64>,
}

fn main() -> ExitCode {
    let frame_limit = std::env::var("THERMIK_FRAMES")
        .ok()
        .and_then(|value| value.parse().ok());

    let create = |window| {
        pollster::block_on(Renderer::new(window)).map(|renderer| App {
            renderer,
            camera: OrbitCamera::new(3.0),
            started: Instant::now(),
            cursor: None,
            dragging: false,
            frames: 0,
            frame_limit,
        })
    };

    match thermik_platform::run(WindowOptions::default(), create, handle) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn handle(app: &mut App, event: Event) -> Control {
    match event {
        Event::Resized { width, height } => app.renderer.resize(width, height),
        Event::Redraw => {
            let elapsed = app.started.elapsed().as_secs_f32();
            let model = Mat4::from_rotation_y(elapsed * 0.7) * Mat4::from_rotation_x(elapsed * 0.3);

            if let Err(error) = app.renderer.render(&app.camera, model) {
                eprintln!("{error}");
                return Control::Exit;
            }

            app.frames += 1;
            if app.frame_limit.is_some_and(|limit| app.frames >= limit) {
                return Control::Exit;
            }
        }
        Event::MouseButton {
            button: MouseButton::Left,
            pressed,
        } => app.dragging = pressed,
        Event::CursorMoved { x, y } => {
            // The delta is measured from the previous position, so the camera does not jump when
            // the drag starts: the position is recorded whether the button is down or not.
            if app.dragging {
                if let Some((previous_x, previous_y)) = app.cursor {
                    let delta_x = (x - previous_x) as f32 * ORBIT_PER_PIXEL;
                    let delta_y = (y - previous_y) as f32 * ORBIT_PER_PIXEL;
                    app.camera.orbit(-delta_x, delta_y);
                }
            }
            app.cursor = Some((x, y));
        }
        Event::MouseWheel { delta } => app.camera.zoom((-delta * 0.1).exp()),
        Event::Key {
            code,
            pressed: true,
        } => match code {
            KeyCode::ArrowLeft => app.camera.orbit(-ORBIT_PER_KEY, 0.0),
            KeyCode::ArrowRight => app.camera.orbit(ORBIT_PER_KEY, 0.0),
            KeyCode::ArrowUp => app.camera.orbit(0.0, ORBIT_PER_KEY),
            KeyCode::ArrowDown => app.camera.orbit(0.0, -ORBIT_PER_KEY),
            _ => {}
        },
        _ => {}
    }

    Control::Continue
}
