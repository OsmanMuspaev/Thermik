//! The vocabulary the platform speaks: events, buttons and the answer to "keep going?".

use winit::keyboard::KeyCode;

/// A mouse button, named instead of numbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    /// The primary button.
    Left,
    /// The secondary button.
    Right,
    /// The middle button, or the wheel pressed down.
    Middle,
    /// Anything else, with the platform's own number.
    Other(u16),
}

impl From<winit::event::MouseButton> for MouseButton {
    fn from(button: winit::event::MouseButton) -> Self {
        match button {
            winit::event::MouseButton::Left => Self::Left,
            winit::event::MouseButton::Right => Self::Right,
            winit::event::MouseButton::Middle => Self::Middle,
            winit::event::MouseButton::Back => Self::Other(3),
            winit::event::MouseButton::Forward => Self::Other(4),
            winit::event::MouseButton::Other(number) => Self::Other(number),
        }
    }
}

/// What the application wants the event loop to do after it has handled an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    /// Keep the window open.
    Continue,
    /// Close the window and return from [`run`](crate::run).
    Exit,
}

/// An input or window event, already translated out of the platform's own types.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// The drawable area changed size, in physical pixels.
    Resized {
        /// New width.
        width: u32,
        /// New height.
        height: u32,
    },
    /// A frame is due.
    Redraw,
    /// A mouse button changed state.
    MouseButton {
        /// Which button.
        button: MouseButton,
        /// Whether it went down or up.
        pressed: bool,
    },
    /// The cursor moved, in physical pixels from the top-left corner of the drawable area.
    CursorMoved {
        /// Horizontal position.
        x: f64,
        /// Vertical position.
        y: f64,
    },
    /// The wheel turned. Positive values scroll up, away from the user.
    MouseWheel {
        /// Distance in wheel notches.
        delta: f32,
    },
    /// The window gained or lost the keyboard focus.
    ///
    /// A key held while the focus leaves never reports its release, so anything tracking held
    /// keys has to forget them here.
    Focused {
        /// Whether the window has focus now.
        focused: bool,
    },
    /// A key changed state. The code names the physical key, so the keyboard layout does not
    /// matter.
    Key {
        /// Which key.
        code: KeyCode,
        /// Whether it went down or up.
        pressed: bool,
    },
}
