//! A window with a spinning cube drawn through the renderer directly.
//!
//! This is the low-level regression check for `thermik-platform` and `thermik-render`: it uses
//! the camera component and the renderer, but not the public application API. Run it with
//! `cargo run --example cube`. Drag with the left button to turn the camera, use the wheel to
//! move closer or further, and the arrow keys to turn it without the mouse. `Escape` closes the
//! window.
//!
//! Set `THERMIK_FRAMES` to a number to close the window after that many frames, which makes the
//! example checkable without a person watching it.

use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

use glam::{Mat4, Vec3};
use thermik_core::{Camera, MaterialData, MaterialId, MeshData, MeshId, Vertex};
use thermik_diag::FrameStats;
use thermik_platform::{Control, Event, KeyCode, MouseButton, Window, WindowOptions};
use thermik_render::{DirectionalLightItem, DrawItem, FrameData, Lights, Renderer};

/// Radians of camera turn per pixel of mouse movement.
const ORBIT_PER_PIXEL: f32 = 0.01;

/// Radians per second the camera turns while an arrow key is held.
const TURN_SPEED: f32 = 1.8;

/// Longest step one frame may take, so a stalled window does not spin the camera on return.
const MAX_STEP: f32 = 0.1;

struct App {
    renderer: Renderer,
    camera: Camera,
    mesh: MeshId,
    material: MaterialId,
    started: Instant,
    last_frame: Instant,
    cursor: Option<(f64, f64)>,
    dragging: bool,
    keys: Keys,
    frames: u64,
    frame_limit: Option<u64>,
    stats: FrameStats,
}

/// Which arrow keys are down.
///
/// The camera turns from the state of these rather than from key events: the system repeats a
/// held key at its own rate after a delay, which reads as a stutter, while a per-frame step of
/// `speed * delta` is as smooth as the frame rate.
#[derive(Default)]
struct Keys {
    left: bool,
    right: bool,
    up: bool,
    down: bool,
}

impl Keys {
    fn set(&mut self, code: KeyCode, pressed: bool) {
        let slot = match code {
            KeyCode::ArrowLeft => &mut self.left,
            KeyCode::ArrowRight => &mut self.right,
            KeyCode::ArrowUp => &mut self.up,
            KeyCode::ArrowDown => &mut self.down,
            _ => return,
        };
        *slot = pressed;
    }

    fn clear(&mut self) {
        *self = Self::default();
    }

    /// Yaw and pitch as -1, 0 or 1, so opposite keys cancel each other.
    fn turn(&self) -> (f32, f32) {
        let yaw = (self.right as i32 - self.left as i32) as f32;
        let pitch = (self.up as i32 - self.down as i32) as f32;
        (yaw, pitch)
    }
}

fn main() -> ExitCode {
    let frame_limit = std::env::var("THERMIK_FRAMES")
        .ok()
        .and_then(|value| value.parse().ok());

    let create = move |window: Arc<Window>| {
        let (width, height) = window.size();
        let mut renderer = pollster::block_on(Renderer::new(window, width, height))?;

        let mesh = MeshId(0);
        renderer.upload_mesh(mesh, &cube());
        let material = MaterialId(0);
        renderer
            .upload_material(
                material,
                &MaterialData {
                    base_color: [0.82, 0.52, 0.28, 1.0],
                    ..MaterialData::default()
                },
                None,
                None,
            )
            .expect("a one-pixel material fits every device");

        Ok::<_, thermik_render::RendererError>(App {
            renderer,
            camera: Camera::new().at(0.0, 2.0, 5.0),
            mesh,
            material,
            started: Instant::now(),
            last_frame: Instant::now(),
            cursor: None,
            dragging: false,
            keys: Keys::default(),
            frames: 0,
            frame_limit,
            stats: FrameStats::new(),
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
            let now = Instant::now();
            let step = now
                .duration_since(app.last_frame)
                .as_secs_f32()
                .min(MAX_STEP);
            app.last_frame = now;

            let (yaw, pitch) = app.keys.turn();
            if yaw != 0.0 || pitch != 0.0 {
                app.camera
                    .orbit(yaw * TURN_SPEED * step, pitch * TURN_SPEED * step);
            }

            let elapsed = now.duration_since(app.started).as_secs_f32();
            let item = DrawItem {
                id: 0,
                mesh: app.mesh,
                material: app.material,
                transform: Mat4::from_rotation_y(elapsed * 0.7)
                    * Mat4::from_rotation_x(elapsed * 0.3),
                layer: 0,
            };
            let frame = FrameData {
                view_projection: app.camera.view_projection(app.renderer.aspect()),
                camera_position: app.camera.eye(),
                near: app.camera.near(),
                far: app.camera.far(),
                items: std::slice::from_ref(&item),
                lights: Lights {
                    sun: Some(DirectionalLightItem {
                        direction: Vec3::new(-0.4, -1.0, -0.3).normalize(),
                        color: Vec3::ONE,
                        intensity: 3.0,
                    }),
                    points: &[],
                },
            };
            if let Err(error) = app.renderer.render(&frame, &mut app.stats, None) {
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
        Event::Key { code, pressed } => app.keys.set(code, pressed),
        // A key released while another window has the focus never arrives, so the camera would
        // keep turning until the key is pressed again.
        Event::Focused { focused: false } => app.keys.clear(),
        _ => {}
    }

    Control::Continue
}

/// A cube of edge one, centred on the origin, with flat normals per face.
fn cube() -> MeshData {
    /// Half the edge, so a cube of edge one is centred on the origin.
    const HALF: f32 = 0.5;

    /// Four corners in order and the outward normal of the face they form.
    struct Face {
        corners: [[f32; 3]; 4],
        normal: [f32; 3],
    }

    const FACES: [Face; 6] = [
        Face {
            corners: [
                [HALF, -HALF, HALF],
                [HALF, -HALF, -HALF],
                [HALF, HALF, -HALF],
                [HALF, HALF, HALF],
            ],
            normal: [1.0, 0.0, 0.0],
        },
        Face {
            corners: [
                [-HALF, -HALF, -HALF],
                [-HALF, -HALF, HALF],
                [-HALF, HALF, HALF],
                [-HALF, HALF, -HALF],
            ],
            normal: [-1.0, 0.0, 0.0],
        },
        Face {
            corners: [
                [-HALF, HALF, HALF],
                [HALF, HALF, HALF],
                [HALF, HALF, -HALF],
                [-HALF, HALF, -HALF],
            ],
            normal: [0.0, 1.0, 0.0],
        },
        Face {
            corners: [
                [-HALF, -HALF, -HALF],
                [HALF, -HALF, -HALF],
                [HALF, -HALF, HALF],
                [-HALF, -HALF, HALF],
            ],
            normal: [0.0, -1.0, 0.0],
        },
        Face {
            corners: [
                [-HALF, -HALF, HALF],
                [HALF, -HALF, HALF],
                [HALF, HALF, HALF],
                [-HALF, HALF, HALF],
            ],
            normal: [0.0, 0.0, 1.0],
        },
        Face {
            corners: [
                [HALF, -HALF, -HALF],
                [-HALF, -HALF, -HALF],
                [-HALF, HALF, -HALF],
                [HALF, HALF, -HALF],
            ],
            normal: [0.0, 0.0, -1.0],
        },
    ];

    let mut vertices = Vec::with_capacity(FACES.len() * 4);
    let mut indices = Vec::with_capacity(FACES.len() * 6);
    for face in &FACES {
        let base = vertices.len() as u32;
        for corner in face.corners {
            vertices.push(Vertex {
                position: corner,
                normal: face.normal,
                uv: [0.0, 0.0],
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    MeshData::new(vertices, indices)
}
