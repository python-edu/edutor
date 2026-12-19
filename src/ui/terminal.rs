//! Single portable terminal adapter. Drop restores all modes on normal
//! return, errors and unwinding; no terminal codes in the editor core.
use super::{
    input::Mode,
    layout::{Row, Size, fit},
};
use crossterm::{
    cursor::{Hide, MoveTo, SetCursorStyle, Show},
    event::{
        DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste,
        EnableFocusChange, EnableMouseCapture,
    },
    execute, queue,
    style::{Attribute, Print, ResetColor, SetAttribute, SetBackgroundColor, SetForegroundColor},
    terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::io::{self, BufWriter, IsTerminal, Stdout, Write};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use super::theme::*;

#[derive(Default)]
pub(crate) struct Screen {
    pub tabs: Vec<Tab>,
    pub status: String,
    pub mode_span: Option<(std::ops::Range<usize>, Mode)>,
    pub gutter: usize,
    pub rows: Vec<Row>,
    pub overlay: Option<Vec<String>>,
    /// Row and byte length of the label preceding an editable input.
    pub overlay_input: Option<(usize, usize)>,
    pub overlay_mnemonics: bool,
    pub suppress_cursor: bool,
}

pub(super) struct Tab {
    pub index: usize,
    pub x: usize,
    pub text: String,
    pub active: bool,
}
impl Tab {
    pub fn width(&self) -> usize {
        UnicodeWidthStr::width(self.text.as_str())
    }
}
pub(super) fn overlay_capacity(size: Size) -> usize {
    size.rows().saturating_sub(4).max(1).min(size.rows())
}

pub(crate) struct Terminal {
    out: BufWriter<Stdout>,
    modal_cursor_color: bool,
    kitty_window_marked: bool,
    #[cfg(unix)]
    keyboard_pushed: bool,
}

impl Terminal {
    pub fn enter() -> io::Result<Self> {
        if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
            return Err(io::Error::other("Edutor needs an interactive terminal"));
        }
        terminal::enable_raw_mode()?;
        // Edutor owns its theme; caller environment must not silently disable it.
        crossterm::style::force_color_output(true);
        // Construct guard before fallible setup so partially applied modes
        // are cleaned up as well.
        let mut guard = Self {
            out: BufWriter::new(io::stdout()),
            modal_cursor_color: false,
            kitty_window_marked: false,
            #[cfg(unix)]
            keyboard_pushed: false,
        };
        execute!(
            guard.out,
            EnterAlternateScreen,
            EnableMouseCapture,
            EnableBracketedPaste,
            EnableFocusChange,
            Hide
        )?;
        // Request extended events without a blocking capability query.
        // Compatible terminals push their keyboard mode; legacy terminals
        // ignore the private CSI sequence. Pop it when leaving the editor.
        #[cfg(unix)]
        {
            use crossterm::event::{
                KeyboardEnhancementFlags as Flags, PushKeyboardEnhancementFlags,
            };
            execute!(
                guard.out,
                PushKeyboardEnhancementFlags(
                    Flags::DISAMBIGUATE_ESCAPE_CODES
                        | Flags::REPORT_EVENT_TYPES
                        | Flags::REPORT_ALTERNATE_KEYS
                        | Flags::REPORT_ALL_KEYS_AS_ESCAPE_CODES
                )
            )?;
            guard.keyboard_pushed = true;
        }
        // Opt-in Kitty conditional mappings can hand specific conflicting
        // shortcuts to Edutor only while this terminal window runs Edutor.
        // No changes to the user's terminal configuration.
        if std::env::var_os("KITTY_WINDOW_ID").is_some() {
            guard.kitty_window_marked = true;
            write!(guard.out, "\x1b]1337;SetUserVar=edutor_active=MQ==\x07")?;
            guard.out.flush()?;
        }
        Ok(guard)
    }

    pub fn size() -> io::Result<Size> {
        let (width, height) = terminal::size()?;
        Ok(Size {
            width: usize::from(width),
            height: usize::from(height),
        })
    }

    pub fn draw(&mut self, screen: &Screen, size: Size) -> io::Result<()> {
        if size.width == 0 || size.height == 0 {
            return Ok(());
        }
        let out = &mut self.out;
        // OSC cursor color is presentation only; terminals without support
        // ignore it. Reset to the terminal default in Insert/Classic and on exit.
        let modal_color = screen.overlay_input.is_none()
            && matches!(screen.mode_span, Some((_, Mode::Normal | Mode::Visual)));
        if modal_color != self.modal_cursor_color {
            if modal_color {
                write!(out, "\x1b]12;#{ACTIVE_FILENAME_HEX:06X}\x1b\\")?;
            } else {
                write!(out, "\x1b]112\x1b\\")?;
            }
            self.modal_cursor_color = modal_color;
        }
        queue!(
            out,
            Hide,
            SetForegroundColor(TEXT),
            SetBackgroundColor(BACKGROUND),
            MoveTo(0, 0),
            Clear(ClearType::UntilNewLine)
        )?;
        for tab in &screen.tabs {
            queue!(out, MoveTo(tab.x as u16, 0), SetForegroundColor(FILENAME))?;
            if tab.active {
                queue!(
                    out,
                    SetForegroundColor(ACTIVE_FILENAME),
                    Print("›"),
                    Print(&tab.text[1..])
                )?;
            } else {
                queue!(out, Print(&tab.text))?;
            }
        }
        let mut cursor = None;
        for i in 0..size.rows() {
            let y = (i + 1) as u16;
            let row = screen.rows.get(i);
            let current = row.is_some_and(|r| r.current);
            let bg = if current { CURRENT } else { BACKGROUND };
            queue!(
                out,
                MoveTo(0, y),
                SetBackgroundColor(bg),
                SetForegroundColor(TEXT),
                Clear(ClearType::UntilNewLine)
            )?;
            if let Some(row) = row {
                if screen.gutter > 0 {
                    let digits = screen.gutter.saturating_sub(1);
                    let label = row.number.map_or_else(|| "".into(), |n| n.to_string());
                    let label = fit(&label, digits);
                    queue!(
                        out,
                        SetForegroundColor(MUTED),
                        Print(format!("{label:>digits$} ")),
                        SetForegroundColor(TEXT)
                    )?;
                }
                let mut x = 0;
                let mut selected = false;
                for glyph in &row.glyphs {
                    if screen
                        .gutter
                        .saturating_add(glyph.x)
                        .saturating_add(glyph.width)
                        > size.width
                    {
                        break;
                    }
                    if glyph.x != x {
                        queue!(out, MoveTo((screen.gutter + glyph.x) as u16, y))?;
                    }
                    if glyph.selected != selected {
                        selected = glyph.selected;
                        queue!(
                            out,
                            SetBackgroundColor(if selected { SELECTED } else { bg })
                        )?;
                    }
                    queue!(out, Print(&glyph.text))?;
                    x = glyph.x + glyph.width;
                }
                if selected {
                    queue!(out, SetBackgroundColor(bg))?;
                }
                if row.clipped && x < size.width.saturating_sub(screen.gutter) {
                    queue!(
                        out,
                        MoveTo((size.width - 1) as u16, y),
                        SetForegroundColor(MUTED),
                        Print("›"),
                        SetForegroundColor(TEXT)
                    )?;
                }
                if let Some(x) = row.cursor_x
                    && screen.gutter + x < size.width
                {
                    cursor = Some(((screen.gutter + x) as u16, y));
                }
            }
        }
        let mut input_cursor = None;
        if let Some(lines) = &screen.overlay {
            let width = lines
                .iter()
                .map(|line| UnicodeWidthStr::width(line.as_str()))
                .max()
                .unwrap_or(1)
                .saturating_add(6)
                .min(size.width.saturating_sub(4).max(1));
            let border = width >= 8 && size.rows() >= 4;
            let height = lines.len().min(overlay_capacity(size));
            let frame = usize::from(border);
            let x = size.width.saturating_sub(width) / 2;
            let y = 1 + size.rows().saturating_sub(height + 2 * frame) / 2;
            if border {
                queue!(
                    out,
                    MoveTo(x as u16, y as u16),
                    SetBackgroundColor(WIDGET),
                    SetForegroundColor(BORDER),
                    Print(format!("┌{}┐", "─".repeat(width - 2)))
                )?;
            }
            for (i, line) in lines.iter().take(height).enumerate() {
                let padding = if border { 2 } else { 0 };
                let limit = width.saturating_sub(2 * (frame + padding));
                let visible = if let Some((row, prefix)) = screen.overlay_input
                    && row == i
                    && limit > prefix + 1
                {
                    let (label, value) = line.split_at(prefix);
                    let budget = limit - prefix - 1; // leave a cell for the caret
                    format!("{label}{}", input_tail(value, budget))
                } else {
                    fit(line, limit)
                };
                let used = UnicodeWidthStr::width(visible.as_str());
                let rest = width.saturating_sub(2 * frame + padding + used);
                queue!(
                    out,
                    MoveTo(x as u16, (y + frame + i) as u16),
                    SetBackgroundColor(WIDGET),
                    SetForegroundColor(BORDER)
                )?;
                if border {
                    queue!(out, Print("│"))?;
                }
                queue!(
                    out,
                    SetForegroundColor(if i == 0 || line.starts_with('[') && line.ends_with(']') {
                        SECTION
                    } else {
                        WIDGET_TEXT
                    }),
                    Print(" ".repeat(padding))
                )?;
                if let Some((row, prefix)) = screen.overlay_input
                    && row == i
                    && visible.len() >= prefix
                {
                    let (label, value) = visible.split_at(prefix);
                    if limit > used {
                        input_cursor =
                            Some(((x + frame + padding + used) as u16, (y + frame + i) as u16));
                    }
                    queue!(
                        out,
                        Print(label),
                        SetBackgroundColor(CURRENT),
                        SetForegroundColor(TEXT),
                        Print(value),
                        Print(" ".repeat(rest.saturating_sub(padding))),
                        SetBackgroundColor(WIDGET),
                        Print(" ".repeat(rest.min(padding)))
                    )?;
                } else if screen.overlay_mnemonics && i == 1 {
                    for (n, ch) in visible.char_indices() {
                        if matches!(n, 0 | 7 | 17) {
                            queue!(
                                out,
                                SetAttribute(Attribute::Bold),
                                Print(ch),
                                SetAttribute(Attribute::NormalIntensity)
                            )?;
                        } else {
                            queue!(out, Print(ch))?;
                        }
                    }
                    queue!(out, Print(" ".repeat(rest)))?;
                } else {
                    queue!(out, Print(visible), Print(" ".repeat(rest)))?;
                }
                if border {
                    queue!(out, SetForegroundColor(BORDER), Print("│"))?;
                }
            }
            if border {
                queue!(
                    out,
                    MoveTo(x as u16, (y + height + 1) as u16),
                    SetBackgroundColor(WIDGET),
                    SetForegroundColor(BORDER),
                    Print(format!("└{}┘", "─".repeat(width - 2)))
                )?;
            }
        }
        if size.height > 1 {
            queue!(
                out,
                MoveTo(0, (size.height - 1) as u16),
                SetBackgroundColor(BAR),
                SetForegroundColor(TEXT),
                Clear(ClearType::UntilNewLine)
            )?;
            let mut remaining = size.width.saturating_sub(1);
            let mode_colors = |mode: Mode| match mode {
                Mode::Normal => NORMAL_MODE,
                Mode::Insert => INSERT_MODE,
                Mode::Visual => VISUAL_MODE,
            };
            let mut part = |value: &str, color, background| -> io::Result<()> {
                let text = fit(value, remaining);
                remaining = remaining.saturating_sub(UnicodeWidthStr::width(text.as_str()));
                queue!(
                    out,
                    SetForegroundColor(color),
                    SetBackgroundColor(background),
                    Print(text)
                )
            };
            if let Some((span, mode)) = &screen.mode_span
                && let (Some(before), Some(label), Some(after)) = (
                    screen.status.get(..span.start),
                    screen.status.get(span.clone()),
                    screen.status.get(span.end..),
                )
            {
                let fg = mode_colors(*mode);
                part(before, TEXT, BAR)?;
                part(label, fg, BAR)?;
                part(after, TEXT, BAR)?;
            } else {
                part(&screen.status, TEXT, BAR)?;
            }
        }
        if let Some((x, y)) = input_cursor {
            queue!(out, SetCursorStyle::SteadyBar, MoveTo(x, y), Show)?;
        } else if !screen.suppress_cursor
            && screen.overlay.is_none()
            && let Some((x, y)) = cursor
        {
            let style = match screen.mode_span.as_ref().map(|(_, mode)| mode) {
                Some(Mode::Normal | Mode::Visual) => SetCursorStyle::SteadyBlock,
                _ => SetCursorStyle::SteadyBar,
            };
            queue!(out, style, MoveTo(x, y), Show)?;
        }
        queue!(out, ResetColor)?;
        out.flush()
    }
}

/// Display the end of long append-only inputs, keeping the caret visible.
fn input_tail(value: &str, budget: usize) -> String {
    let safe = fit(value, usize::MAX);
    if UnicodeWidthStr::width(safe.as_str()) <= budget {
        return safe;
    }
    let mut start = safe.len();
    let mut used = 1; // ellipsis
    for (index, grapheme) in safe.grapheme_indices(true).rev() {
        let width = UnicodeWidthStr::width(grapheme);
        if used + width > budget {
            break;
        }
        used += width;
        start = index;
    }
    if budget == 0 {
        String::new()
    } else {
        format!("…{}", &safe[start..])
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        #[cfg(unix)]
        if self.keyboard_pushed {
            let _ = execute!(self.out, crossterm::event::PopKeyboardEnhancementFlags);
        }
        if self.kitty_window_marked {
            let _ = write!(self.out, "\x1b]1337;SetUserVar=edutor_active\x07");
        }
        if self.modal_cursor_color {
            let _ = write!(self.out, "\x1b]112\x1b\\");
        }
        let _ = execute!(
            self.out,
            SetCursorStyle::DefaultUserShape,
            ResetColor,
            Show,
            DisableBracketedPaste,
            DisableFocusChange,
            DisableMouseCapture,
            LeaveAlternateScreen
        );
        let _ = terminal::disable_raw_mode();
    }
}
