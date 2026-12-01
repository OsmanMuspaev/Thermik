//! Window, input and platform details, macOS first.
//!
//! The platform layer owns the event loop and translates the windowing library's events into
//! [`Event`]s. Nothing above it sees a `winit` type, except the [`KeyCode`] re-export, which is
//! plain data.

mod event;
mod window;

pub use event::{Control, Event, MouseButton};
pub use window::{run, RunError, Window, WindowOptions};
pub use winit::keyboard::KeyCode;
