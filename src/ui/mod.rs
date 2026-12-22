//! Terminal frontend: event conversion, rendering and host loop only.
mod input;
mod terminal;

use crossterm::event::{self, Event, MouseEvent, MouseEventKind};
use edutor::{
    app::Editor,
    presentation::{frame::Screen, layout},
};
use std::{path::PathBuf, time::Duration};
use terminal::Terminal;

pub(crate) fn run(paths: Vec<PathBuf>) -> layout::Result<()> {
    let mut terminal = Terminal::enter()?;
    let mut editor = Editor::new(paths, Terminal::size()?)?;
    crate::clipboard::attach(&mut editor);
    let mut screen = Screen::default();
    let result: layout::Result<()> = (|| {
        let mut redraw = true;
        while editor.running() {
            redraw |= editor.tick()?;
            if !editor.running() {
                break;
            }
            if redraw {
                if let Err(error) = editor.screen(&mut screen) {
                    screen.rows.clear();
                    screen.status = format!("F1 Help    View unavailable: {error}");
                    screen.mode_span = None;
                    screen.column_span = None;
                    screen.clock_span = None;
                    screen.suppress_cursor = true;
                }
                terminal.draw(&screen, editor.size())?;
                redraw = false;
            }
            let timeout = editor.poll_interval();
            if event::poll(timeout)? {
                for index in 0..128 {
                    if index != 0 && !event::poll(Duration::from_millis(1))? {
                        break;
                    }
                    let event = event::read()?;
                    if redraw
                        && matches!(
                            event,
                            Event::Mouse(MouseEvent {
                                kind: MouseEventKind::Down(_) | MouseEventKind::Drag(_),
                                ..
                            })
                        )
                    {
                        editor.screen(&mut screen)?;
                        terminal.draw(&screen, editor.size())?;
                    }
                    let reported_key = if editor.diagnostic_active() {
                        input::key_description(&event)
                    } else {
                        None
                    };
                    let event = input::normalized_event(event);
                    if let Err(error) = editor.event(event, &screen, reported_key.as_deref()) {
                        editor.message(error.to_string());
                    }
                    redraw = true;
                    if !editor.running() {
                        break;
                    }
                }
            }
        }
        Ok(())
    })();
    drop(terminal);
    editor.shutdown();
    result
}
