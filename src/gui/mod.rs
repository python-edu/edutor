//! Native desktop host. Window lifecycle and event conversion only.
mod input;
mod raster;

use edutor::{
    app::Editor,
    interaction::events::{Event, KeyModifiers, MouseButton, MouseEvent, MouseEventKind},
    presentation::{frame::Screen, layout},
};
use raster::Raster;
use std::{num::NonZeroU32, path::PathBuf, rc::Rc, time::Instant};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::{ElementState, Ime, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowId},
};

pub(crate) fn run(paths: Vec<PathBuf>) -> layout::Result<()> {
    let events = EventLoop::new()?;
    let mut host = Host {
        paths,
        view: None,
        error: None,
    };
    let result = events.run_app(&mut host);
    if let Some(view) = host.view.take() {
        // Release the native surface/window before waiting on file workers.
        let View {
            editor,
            surface,
            _context,
            window,
            ..
        } = view;
        drop(surface);
        drop(_context);
        drop(window);
        editor.shutdown();
    }
    result?;
    if let Some(error) = host.error {
        return Err(error.into());
    }
    Ok(())
}

struct Host {
    paths: Vec<PathBuf>,
    view: Option<View>,
    error: Option<String>,
}

impl Host {
    fn fail(&mut self, events: &ActiveEventLoop, error: impl std::fmt::Display) {
        self.error = Some(error.to_string());
        events.exit();
    }
}

impl ApplicationHandler for Host {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.view.is_none() {
            match View::new(events, std::mem::take(&mut self.paths)) {
                Ok(view) => self.view = Some(view),
                Err(error) => self.fail(events, error),
            }
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(view) = &mut self.view else {
            return;
        };
        if id != view.window.id() {
            return;
        }
        if matches!(event, WindowEvent::Destroyed) {
            events.exit();
            return;
        }
        if let Err(error) = view.event(event) {
            self.fail(events, error);
            return;
        }
        if !view.editor.running() {
            events.exit();
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        let Some(view) = &mut self.view else {
            return;
        };
        match view.editor.tick() {
            Ok(changed) => {
                if changed {
                    view.invalidate();
                }
            }
            Err(error) => {
                self.fail(events, error);
                return;
            }
        }
        if !view.editor.running() {
            events.exit();
        } else {
            events.set_control_flow(ControlFlow::WaitUntil(
                Instant::now() + view.editor.poll_interval(),
            ));
        }
    }
}

struct View {
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
    _context: softbuffer::Context<Rc<Window>>,
    window: Rc<Window>,
    editor: Editor,
    screen: Screen,
    raster: Raster,
    modifiers: KeyModifiers,
    pointer: (usize, usize),
    dragging: bool,
    redraw: bool,
    ime: bool,
}

impl View {
    fn new(events: &ActiveEventLoop, paths: Vec<PathBuf>) -> layout::Result<Self> {
        let window = Rc::new(
            events.create_window(
                Window::default_attributes()
                    .with_title("Edutor")
                    .with_inner_size(LogicalSize::new(1000.0, 700.0))
                    .with_min_inner_size(LogicalSize::new(320.0, 180.0)),
            )?,
        );
        let context = softbuffer::Context::new(window.clone())?;
        let surface = softbuffer::Surface::new(&context, window.clone())?;
        let raster = Raster::new(window.scale_factor());
        let size = window.inner_size();
        let mut editor = Editor::new(paths, raster.size(size.width, size.height))?;
        crate::clipboard::attach(&mut editor);
        let mut screen = Screen::default();
        editor.screen(&mut screen)?;
        let ime = editor.accepts_text_input();
        window.set_ime_allowed(ime);
        window.request_redraw();
        Ok(Self {
            surface,
            _context: context,
            window,
            editor,
            screen,
            raster,
            modifiers: KeyModifiers::NONE,
            pointer: (0, 0),
            dragging: false,
            redraw: true,
            ime,
        })
    }

    fn invalidate(&mut self) {
        self.redraw = true;
        self.window.request_redraw();
    }

    fn refresh(&mut self) {
        if let Err(error) = self.editor.screen(&mut self.screen) {
            self.screen.rows.clear();
            self.screen.status = format!("F1 Help    View unavailable: {error}");
            self.screen.mode_span = None;
            self.screen.column_span = None;
            self.screen.clock_span = None;
            self.screen.suppress_cursor = true;
        }
        let ime = self.editor.accepts_text_input();
        if self.ime != ime {
            self.ime = ime;
            self.window.set_ime_allowed(ime);
        }
    }

    fn dispatch(&mut self, event: Event, reported_key: Option<&str>) {
        if self.redraw
            && matches!(
                &event,
                Event::Mouse(MouseEvent {
                    kind: MouseEventKind::Down(_) | MouseEventKind::Drag(_),
                    ..
                })
            )
        {
            self.refresh();
        }
        if let Err(error) = self.editor.event(event, &self.screen, reported_key) {
            self.editor.message(error.to_string());
        }
        self.invalidate();
        // Keep native IME routing current even if RedrawRequested is delayed.
        let ime = self.editor.accepts_text_input();
        if self.ime != ime {
            self.ime = ime;
            self.window.set_ime_allowed(ime);
        }
    }

    fn render(&mut self) -> layout::Result<()> {
        self.refresh();
        let size = self.window.inner_size();
        let (Some(width), Some(height)) =
            (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        else {
            return Ok(());
        };
        self.surface.resize(width, height)?;
        let mut buffer = self.surface.buffer_mut()?;
        self.raster
            .draw(&mut buffer, size.width, size.height, &self.screen)?;
        self.window.pre_present_notify();
        buffer.present()?;
        self.redraw = false;
        Ok(())
    }

    fn resize(&mut self, size: PhysicalSize<u32>) {
        if size.width == 0 || size.height == 0 {
            return;
        }
        let size = self.raster.size(size.width, size.height);
        self.dispatch(Event::Resize(size.width, size.height), None);
    }

    fn mouse_position(&self, position: PhysicalPosition<f64>) -> (usize, usize) {
        let size = self.editor.size();
        (
            (position.x.max(0.0) as usize / self.raster.cell_width)
                .min(size.width.saturating_sub(1)),
            (position.y.max(0.0) as usize / self.raster.cell_height)
                .min(size.height.saturating_sub(1)),
        )
    }

    fn mouse(&mut self, kind: MouseEventKind) {
        self.dispatch(
            Event::Mouse(MouseEvent {
                kind,
                column: self.pointer.0,
                row: self.pointer.1,
                modifiers: self.modifiers,
            }),
            None,
        );
    }

    fn wheel(&mut self, delta: MouseScrollDelta) {
        let (x, y) = match delta {
            MouseScrollDelta::LineDelta(x, y) => (f64::from(x), f64::from(y)),
            MouseScrollDelta::PixelDelta(position) => (
                position.x / self.raster.cell_width as f64,
                position.y / self.raster.cell_height as f64,
            ),
        };
        let (kind, magnitude) = if y.abs() >= x.abs() && y != 0.0 {
            (
                if y > 0.0 {
                    MouseEventKind::ScrollUp
                } else {
                    MouseEventKind::ScrollDown
                },
                y.abs(),
            )
        } else if x != 0.0 {
            (
                if x > 0.0 {
                    MouseEventKind::ScrollLeft
                } else {
                    MouseEventKind::ScrollRight
                },
                x.abs(),
            )
        } else {
            return;
        };
        for _ in 0..(magnitude.ceil() as usize).min(8) {
            self.mouse(kind);
        }
    }

    fn event(&mut self, event: WindowEvent) -> layout::Result<()> {
        match event {
            WindowEvent::CloseRequested => {
                self.editor.request_quit();
                self.invalidate();
            }
            WindowEvent::RedrawRequested => self.render()?,
            WindowEvent::Resized(size) => self.resize(size),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.raster.set_scale(scale_factor);
                self.resize(self.window.inner_size());
            }
            WindowEvent::ModifiersChanged(state) => {
                self.modifiers = input::modifiers(state.state())
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } => {
                let description = self.editor.diagnostic_active().then(|| {
                    format!(
                        "{:?}: {:?} {:?}",
                        event.state, event.logical_key, self.modifiers
                    )
                });
                self.dispatch(input::key(&event, self.modifiers), description.as_deref());
            }
            WindowEvent::Ime(Ime::Commit(text)) => self.dispatch(Event::Text(text), None),
            WindowEvent::Focused(focused) => {
                if !focused {
                    self.modifiers = KeyModifiers::NONE;
                    if self.dragging {
                        self.dragging = false;
                        self.mouse(MouseEventKind::Up(MouseButton::Left));
                    }
                }
                self.dispatch(
                    if focused {
                        Event::FocusGained
                    } else {
                        Event::FocusLost
                    },
                    None,
                );
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.pointer = self.mouse_position(position);
                if self.dragging {
                    self.mouse(MouseEventKind::Drag(MouseButton::Left));
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if let Some(button) = input::mouse(button) {
                    if button == MouseButton::Left {
                        self.dragging = state == ElementState::Pressed;
                    }
                    self.mouse(if state == ElementState::Pressed {
                        MouseEventKind::Down(button)
                    } else {
                        MouseEventKind::Up(button)
                    });
                }
            }
            WindowEvent::MouseWheel { delta, .. } => self.wheel(delta),
            _ => {}
        }
        Ok(())
    }
}
