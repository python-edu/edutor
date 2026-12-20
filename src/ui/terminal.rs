//! Single portable terminal adapter. Drop restores all modes on normal
//! return, errors and unwinding; no terminal codes in the editor core.
use super::{
    input::Mode,
    layout::{Row, Size, fit},
    menu::{Role, Span},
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
    pub help_start: usize,
    pub mode_span: Option<(std::ops::Range<usize>, Mode)>,
    pub gutter: usize,
    pub rows: Vec<Row>,
    pub overlay: Option<Vec<String>>,
    /// Row and byte length of the label preceding an editable input.
    pub overlay_input: Option<(usize, usize)>,
    pub overlay_accent: Option<std::ops::Range<usize>>,
    pub overlay_caret: Option<usize>,
    pub overlay_mnemonics: bool,
    pub overlay_spans: Vec<Span>,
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

/// Content rectangle used by rendering and mouse hit testing.
pub(super) fn overlay_bounds(screen: &Screen, size: Size) -> Option<(usize, usize, usize, usize)> {
    let lines = screen.overlay.as_ref()?;
            let width = lines
                .iter()
                .map(|line| UnicodeWidthStr::width(line.as_str()))
                .max()
                .unwrap_or(1)
                .saturating_add(if screen.overlay_input.is_some() { 7 } else { 6 })
                .max(if screen.overlay_input.is_some() {
                    size.width * 3 / 5
                } else {
                    0
                })
                .min(size.width.saturating_sub(4).max(1));
            let border = width >= 8 && size.rows() >= 4;
            let height = lines.len().min(overlay_capacity(size));
            let frame = usize::from(border);
            let x = size.width.saturating_sub(width) / 2;
            let y = 1 + size.rows().saturating_sub(height + 2 * frame) / 2;
    Some((x + frame, y + frame, width.saturating_sub(2 * frame), height))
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
                .saturating_add(if screen.overlay_input.is_some() { 7 } else { 6 })
                .max(if screen.overlay_input.is_some() {
                    size.width * 3 / 5
                } else {
                    0
                })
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
                let mut field_cursor = None;
                let visible = if let Some((row, prefix)) = screen.overlay_input
                    && row == i
                    && let Some(label) = line.get(..prefix)
                    && limit > UnicodeWidthStr::width(label) + 1
                {
                    let value = &line[prefix..];
                    let label_width = UnicodeWidthStr::width(label);
                    let budget = limit - label_width - 1;
                    let caret = screen.overlay_caret.unwrap_or(value.len());
                    let (display, column) = input_window(value, caret, budget);
                    field_cursor = Some(label_width + column);
                    format!("{label}{display}")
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
                    if let Some(column) = field_cursor {
                        input_cursor = Some((
                            (x + frame + padding + column) as u16,
                            (y + frame + i) as u16,
                        ));
                    }
                    if let Some(accent) = &screen.overlay_accent
                        && accent.end <= label.len()
                    {
                        queue!(
                            out,
                            Print(&label[..accent.start]),
                            SetForegroundColor(COMMAND),
                            Print(&label[accent.clone()]),
                            SetForegroundColor(SECTION),
                            Print(&label[accent.end..])
                        )?;
                    } else {
                        queue!(out, Print(label))?;
                    }
                    queue!(
                        out,
                        SetBackgroundColor(CURRENT),
                        SetForegroundColor(TEXT),
                        Print(value),
                        Print(" ".repeat(rest.saturating_sub(padding))),
                        SetBackgroundColor(WIDGET),
                        Print(" ".repeat(rest.min(padding)))
                    )?;
                } else if screen.overlay_mnemonics && i == 2 {
                    for (n, ch) in visible.char_indices() {
                        if matches!(n, 0 | 7 | 17) {
                            queue!(
                                out,
                                SetForegroundColor(MNEMONIC),
                                SetAttribute(Attribute::Bold),
                                Print(ch),
                                SetAttribute(Attribute::NormalIntensity),
                                SetForegroundColor(WIDGET_TEXT)
                            )?;
                        } else {
                            queue!(out, Print(ch))?;
                        }
                    }
                    queue!(out, Print(" ".repeat(rest)))?;
                } else {
                    let spans: Vec<_> = screen
                        .overlay_spans
                        .iter()
                        .filter(|span| span.row == i)
                        .collect();
                    let focused = spans.iter().any(|span| span.role == Role::PickerFocus);
                    if focused { queue!(out, SetBackgroundColor(PICKER_FOCUS))?; }
                    if spans.is_empty() {
                        queue!(out, Print(visible))?;
                    } else {
                        // Emit each contiguous style run once. Selection and
                        // search highlighting are mutually exclusive.
                        let mut start = 0;
                        let mut color = WIDGET_TEXT;
                        for (index, grapheme) in visible.grapheme_indices(true) {
                            let end = index + grapheme.len();
                            let contains = |role| {
                                spans.iter().any(|span| {
                                    span.role == role
                                        && span.range.start < end
                                        && index < span.range.end
                                })
                            };
                            let next = if contains(Role::PickerMarked) {
                                PICKER_MARKED
                            } else if contains(Role::Match) {
                                MENU_MATCH
                            } else if contains(Role::Selected) {
                                MENU_SELECTED
                            } else {
                                WIDGET_TEXT
                            };
                            if next != color {
                                queue!(
                                    out,
                                    SetForegroundColor(color),
                                    Print(&visible[start..index])
                                )?;
                                start = index;
                                color = next;
                            }
                        }
                        queue!(out, SetForegroundColor(color), Print(&visible[start..]))?;
                    }
                    queue!(out, Print(" ".repeat(rest)), SetBackgroundColor(WIDGET))?;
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
                part(before, COMMENT, BAR)?;
                part(label, fg, BAR)?;
                part(after, COMMENT, BAR)?;
            } else {
                part(&screen.status, COMMENT, BAR)?;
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

/// Keep the caret visible inside long inputs without cutting graphemes.
fn input_window(value: &str, caret: usize, budget: usize) -> (String, usize) {
    let before = fit(&value[..caret], usize::MAX);
    let after = fit(&value[caret..], usize::MAX);
    let mut start = 0;
    let mut column = UnicodeWidthStr::width(before.as_str());
    if column > budget {
        let mut used = 1;
        start = before.len();
        for (index, grapheme) in before.grapheme_indices(true).rev() {
            let width = UnicodeWidthStr::width(grapheme);
            if used + width > budget {
                break;
            }
            start = index;
            used += width;
        }
        column = used.min(budget);
    }
    let display = if start == 0 {
        before
    } else if budget == 0 {
        String::new()
    } else {
        format!("…{}", &before[start..])
    };
    let suffix = fit(&after, budget.saturating_sub(column));
    (format!("{display}{suffix}"), column)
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
