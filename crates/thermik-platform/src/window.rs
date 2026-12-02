//! The window and the event loop that drives it.

use std::fmt;
use std::sync::Arc;

use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};
use winit::window::{Window as WinitWindow, WindowAttributes, WindowLevel};

use crate::event::{Control, Event, MouseButton};

/// How the window is created.
#[derive(Clone, Debug)]
pub struct WindowOptions {
    /// Shown in the title bar.
    pub title: String,
    /// Width in logical pixels.
    pub width: u32,
    /// Height in logical pixels.
    pub height: u32,
    /// Whether the window stays above other applications.
    ///
    /// A benchmark needs it: macOS stops presenting an occluded window at the display rate, so
    /// the frame loop stops waiting for vertical sync and measures nothing useful.
    pub always_on_top: bool,
}

impl Default for WindowOptions {
    fn default() -> Self {
        Self {
            title: "Thermik".to_string(),
            width: 1280,
            height: 720,
            always_on_top: false,
        }
    }
}

/// A window that a renderer can draw into.
///
/// The platform keeps the window alive for as long as the event loop runs, and hands out a
/// shared handle so the renderer can create a surface from it.
#[derive(Debug)]
pub struct Window {
    inner: WinitWindow,
}

impl Window {
    /// Size of the drawable area in physical pixels. Zero while the window is minimised.
    pub fn size(&self) -> (u32, u32) {
        let size = self.inner.inner_size();
        (size.width, size.height)
    }

    /// Asks the platform for one more [`Event::Redraw`].
    pub fn request_redraw(&self) {
        self.inner.request_redraw();
    }
}

impl HasWindowHandle for Window {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        self.inner.window_handle()
    }
}

impl HasDisplayHandle for Window {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        self.inner.display_handle()
    }
}

/// Why [`run`] returned without the application asking it to.
#[derive(Debug)]
pub enum RunError<E> {
    /// The event loop itself stopped with an error.
    EventLoop(winit::error::EventLoopError),
    /// The window could not be created.
    Window(winit::error::OsError),
    /// The application could not be created, so the loop never started.
    App(E),
}

impl<E: fmt::Display> fmt::Display for RunError<E> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EventLoop(error) => write!(
                formatter,
                "the event loop stopped with an error: {error}.\n\
                 What to do: run the application on the machine's main thread and inside a \
                 graphical session."
            ),
            Self::Window(error) => write!(
                formatter,
                "the window could not be created: {error}.\n\
                 What to do: check that the process may open a window on this display."
            ),
            Self::App(error) => write!(formatter, "{error}"),
        }
    }
}

impl<E: fmt::Debug + fmt::Display> std::error::Error for RunError<E> {}

/// Opens a window and runs the event loop until it closes.
///
/// `create` runs once, when the window exists, and returns the application's state. `handle` runs
/// for every [`Event`] and decides whether the loop continues.
///
/// The loop exits on the window's close button and on `Escape` without asking `handle`, and
/// whenever `handle` returns [`Control::Exit`].
pub fn run<A, E, C, H>(options: WindowOptions, create: C, handle: H) -> Result<(), RunError<E>>
where
    C: FnOnce(Arc<Window>) -> Result<A, E>,
    H: FnMut(&mut A, Event) -> Control,
{
    let event_loop = EventLoop::new().map_err(RunError::EventLoop)?;
    // Animation wants a frame every refresh; waiting for input would freeze it between events.
    event_loop.set_control_flow(ControlFlow::Poll);

    let mut runner = Runner {
        options,
        create: Some(create),
        handle,
        app: None,
        window: None,
        failure: None,
    };
    let outcome = event_loop.run_app(&mut runner);

    if let Some(failure) = runner.failure {
        return Err(failure);
    }
    outcome.map_err(RunError::EventLoop)
}

struct Runner<A, E, C, H> {
    options: WindowOptions,
    create: Option<C>,
    handle: H,
    app: Option<A>,
    window: Option<Arc<Window>>,
    failure: Option<RunError<E>>,
}

impl<A, E, C, H> ApplicationHandler for Runner<A, E, C, H>
where
    C: FnOnce(Arc<Window>) -> Result<A, E>,
    H: FnMut(&mut A, Event) -> Control,
{
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        // Resumed can arrive more than once; the window is created on the first one only.
        if self.app.is_some() || self.failure.is_some() {
            return;
        }

        let level = if self.options.always_on_top {
            WindowLevel::AlwaysOnTop
        } else {
            WindowLevel::Normal
        };
        let attributes = WindowAttributes::default()
            .with_title(self.options.title.clone())
            .with_inner_size(LogicalSize::new(self.options.width, self.options.height))
            .with_window_level(level);

        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(Window { inner: window }),
            Err(error) => {
                self.failure = Some(RunError::Window(error));
                event_loop.exit();
                return;
            }
        };

        let Some(create) = self.create.take() else {
            return;
        };

        match create(window.clone()) {
            Ok(app) => {
                self.app = Some(app);
                self.window = Some(window);
            }
            Err(error) => {
                self.failure = Some(RunError::App(error));
                event_loop.exit();
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: winit::window::WindowId,
        event: WindowEvent,
    ) {
        let Some(app) = self.app.as_mut() else {
            return;
        };

        let event = match event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
                return;
            }
            WindowEvent::Resized(size) => Event::Resized {
                width: size.width,
                height: size.height,
            },
            WindowEvent::RedrawRequested => Event::Redraw,
            WindowEvent::Focused(focused) => Event::Focused { focused },
            WindowEvent::MouseInput { state, button, .. } => Event::MouseButton {
                button: MouseButton::from(button),
                pressed: state == ElementState::Pressed,
            },
            WindowEvent::CursorMoved { position, .. } => Event::CursorMoved {
                x: position.x,
                y: position.y,
            },
            WindowEvent::MouseWheel { delta, .. } => Event::MouseWheel {
                delta: match delta {
                    MouseScrollDelta::LineDelta(_, lines) => lines,
                    // A pixel delta has no line height; 20 pixels is close to one notch.
                    MouseScrollDelta::PixelDelta(position) => (position.y / 20.0) as f32,
                },
            },
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state == ElementState::Pressed
                    && event.physical_key == PhysicalKey::Code(KeyCode::Escape)
                {
                    event_loop.exit();
                    return;
                }
                let PhysicalKey::Code(code) = event.physical_key else {
                    return;
                };
                Event::Key {
                    code,
                    pressed: event.state == ElementState::Pressed,
                }
            }
            _ => return,
        };

        if (self.handle)(app, event) == Control::Exit {
            event_loop.exit();
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        // The window animates, so every pass through the loop asks for the next frame.
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
}
