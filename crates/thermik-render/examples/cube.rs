//! A window with a spinning cube.
//!
//! Run with `cargo run --example cube`. Set `THERMIK_FRAMES` to a number to close the window
//! after that many frames, which makes the example checkable without a person watching it.

use std::process::ExitCode;

use thermik_platform::{Control, Event, WindowOptions};
use thermik_render::Renderer;

struct App {
    renderer: Renderer,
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
            if let Err(error) = app.renderer.render() {
                eprintln!("{error}");
                return Control::Exit;
            }
            app.frames += 1;
            if app.frame_limit.is_some_and(|limit| app.frames >= limit) {
                return Control::Exit;
            }
        }
        _ => {}
    }
    Control::Continue
}
