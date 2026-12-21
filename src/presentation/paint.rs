//! One shared cell painter. The hosts implement only drawing primitives.
use super::{
    frame::{OverlayGeometry, Screen, overlay_geometry},
    layout::{Size, fit, input_window},
    menu::{row_background, text_color},
    theme::*,
};
use crate::interaction::Mode;
use std::{borrow::Cow, io};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cursor {
    Bar,
    Block,
}

pub enum Op<'a> {
    Position(usize, usize),
    Foreground(Rgb),
    Background(Rgb),
    ClearLine,
    Text(Cow<'a, str>),
    Bold(bool),
    CursorShape(Cursor),
    Hide,
    Show,
    Reset,
}

pub trait Canvas {
    fn apply(&mut self, operation: Op<'_>) -> io::Result<()>;
}

fn foreground(color: Rgb) -> Op<'static> {
    Op::Foreground(color)
}
fn background(color: Rgb) -> Op<'static> {
    Op::Background(color)
}
fn text<'a>(value: impl Into<Cow<'a, str>>) -> Op<'a> {
    Op::Text(value.into())
}

macro_rules! paint {
    ($canvas:expr, $($op:expr),+ $(,)?) => {{
        (|| -> io::Result<()> {
            $($canvas.apply($op)?;)+
            Ok(())
        })()
    }};
}

pub fn draw(canvas: &mut impl Canvas, screen: &Screen, size: Size) -> io::Result<()> {
    if size.width == 0 || size.height == 0 {
        return Ok(());
    }
    paint!(
        canvas,
        Op::Hide,
        foreground(TEXT),
        background(BACKGROUND),
        Op::Position(0, 0),
        Op::ClearLine
    )?;
    for tab in &screen.tabs {
        paint!(canvas, Op::Position(tab.x, 0), foreground(FILENAME))?;
        if tab.active {
            paint!(
                canvas,
                foreground(ACTIVE_FILENAME),
                text("›"),
                text(&tab.text[1..])
            )?;
        } else {
            paint!(canvas, text(tab.text.as_str()))?;
        }
    }
    let mut cursor = None;
    for i in 0..size.rows() {
        let y = i + 1;
        let row = screen.rows.get(i);
        let current = row.is_some_and(|r| r.current);
        let bg = if current { CURRENT } else { BACKGROUND };
        paint!(
            canvas,
            Op::Position(0, y),
            background(bg),
            foreground(TEXT),
            Op::ClearLine
        )?;
        let overflow = if current { RULER_CURRENT } else { RULER };
        let cell_bg = |x: usize| if screen.ruler.is_some_and(|limit| x >= limit) { overflow } else { bg };
        if let Some(limit) = screen.ruler {
            let from = screen.gutter.saturating_add(limit);
            if from < size.width {
                paint!(canvas, Op::Position(from, y), background(overflow),
                    Op::ClearLine, Op::Position(0, y), background(bg))?;
            }
        }
        if let Some(row) = row {
            if screen.gutter > 0 {
                let digits = screen.gutter.saturating_sub(1);
                let label = row.number.map_or_else(|| "".into(), |n| n.to_string());
                let label = fit(&label, digits);
                paint!(
                    canvas,
                    foreground(MUTED),
                    text(format!("{label:>digits$} ")),
                    foreground(TEXT)
                )?;
            }
            let mut x = 0;
            let mut glyph_bg = bg;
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
                    paint!(canvas, Op::Position(screen.gutter + glyph.x, y))?;
                }
                let next_bg = if glyph.selected { SELECTED } else { cell_bg(glyph.x) };
                if next_bg != glyph_bg {
                    glyph_bg = next_bg;
                    paint!(canvas, background(glyph_bg))?;
                }
                paint!(canvas, text(glyph.text.as_str()))?;
                x = glyph.x + glyph.width;
            }
            if row.clipped && x < size.width.saturating_sub(screen.gutter) {
                paint!(
                    canvas,
                    Op::Position(size.width - 1, y),
                    background(cell_bg(size.width.saturating_sub(screen.gutter + 1))),
                    foreground(MUTED),
                    text("›"),
                    foreground(TEXT)
                )?;
            }
            if let Some(x) = row.cursor_x
                && screen.gutter + x < size.width
            {
                cursor = Some((screen.gutter + x, y));
            }
        }
    }
    let mut input_cursor = None;
    if let (Some(lines), Some(geometry)) = (&screen.overlay, overlay_geometry(screen, size)) {
        let frame = geometry.frame();
        let OverlayGeometry {
            x,
            y,
            width,
            height,
            border,
        } = geometry;
        if border {
            paint!(
                canvas,
                Op::Position(x, y),
                background(WIDGET),
                foreground(BORDER),
                text(format!("┌{}┐", "─".repeat(width - 2)))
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
            paint!(
                canvas,
                Op::Position(x, y + frame + i),
                background(WIDGET),
                foreground(BORDER)
            )?;
            if border {
                paint!(canvas, text("│"))?;
            }
            paint!(
                canvas,
                foreground(if i == 0 || line.starts_with('[') && line.ends_with(']') {
                    SECTION
                } else {
                    WIDGET_TEXT
                }),
                text(" ".repeat(padding))
            )?;
            if let Some((row, prefix)) = screen.overlay_input
                && row == i
                && visible.len() >= prefix
            {
                let (label, value) = visible.split_at(prefix);
                if let Some(column) = field_cursor {
                    input_cursor = Some((x + frame + padding + column, y + frame + i));
                }
                if let Some(accent) = &screen.overlay_accent
                    && accent.end <= label.len()
                {
                    paint!(
                        canvas,
                        text(&label[..accent.start]),
                        foreground(COMMAND),
                        text(&label[accent.clone()]),
                        foreground(SECTION),
                        text(&label[accent.end..])
                    )?;
                } else {
                    paint!(canvas, text(label))?;
                }
                paint!(
                    canvas,
                    background(CURRENT),
                    foreground(TEXT),
                    text(value),
                    text(" ".repeat(rest.saturating_sub(padding))),
                    background(WIDGET),
                    text(" ".repeat(rest.min(padding)))
                )?;
            } else if screen.overlay_mnemonics && i == 2 {
                for (n, ch) in visible.char_indices() {
                    if matches!(n, 0 | 7 | 17) {
                        paint!(
                            canvas,
                            foreground(MNEMONIC),
                            Op::Bold(true),
                            text(ch.to_string()),
                            Op::Bold(false),
                            foreground(WIDGET_TEXT)
                        )?;
                    } else {
                        paint!(canvas, text(ch.to_string()))?;
                    }
                }
                paint!(canvas, text(" ".repeat(rest)))?;
            } else {
                let spans: Vec<_> = screen
                    .overlay_spans
                    .iter()
                    .filter(|span| span.row == i)
                    .collect();
                let row_bg = row_background(&spans);
                if row_bg != WIDGET {
                    paint!(canvas, background(row_bg))?;
                }
                if spans.is_empty() {
                    paint!(canvas, text(visible.as_str()))?;
                } else {
                    // Emit each contiguous style run once. Selection and
                    // search highlighting are mutually exclusive.
                    let mut start = 0;
                    let mut color = WIDGET_TEXT;
                    for (index, grapheme) in visible.grapheme_indices(true) {
                        let end = index + grapheme.len();
                        let next = text_color(&spans, index..end);
                        if next != color {
                            paint!(canvas, foreground(color), text(&visible[start..index]))?;
                            start = index;
                            color = next;
                        }
                    }
                    paint!(canvas, foreground(color), text(&visible[start..]))?;
                }
                paint!(canvas, text(" ".repeat(rest)), background(WIDGET))?;
            }
            if border {
                paint!(canvas, foreground(BORDER), text("│"))?;
            }
        }
        if border {
            paint!(
                canvas,
                Op::Position(x, y + height + 1),
                background(WIDGET),
                foreground(BORDER),
                text(format!("└{}┘", "─".repeat(width - 2)))
            )?;
        }
    }
    if size.height > 1 {
        paint!(
            canvas,
            Op::Position(0, size.height - 1),
            background(BAR),
            foreground(TEXT),
            Op::ClearLine
        )?;
        let mut remaining = size.width.saturating_sub(1);
        let mode_colors = |mode: Mode| match mode {
            Mode::Normal => NORMAL_MODE,
            Mode::Insert => INSERT_MODE,
            Mode::Visual => VISUAL_MODE,
        };
        let mut part = |value: &str, color, bg| -> io::Result<()> {
            let clipped = fit(value, remaining);
            remaining = remaining.saturating_sub(UnicodeWidthStr::width(clipped.as_str()));
            paint!(canvas, foreground(color), background(bg), text(clipped))
        };
        let mut at = 0;
        // Status spans are ordered: modal mode on the left, column value on
        // the right. Their offsets are bytes, not screen cells.
        let spans = [
            screen.mode_span.as_ref().map(|(span, mode)| (span, mode_colors(*mode))),
            screen.column_span.as_ref().map(|span| (span, STATUS_COLUMN)),
        ];
        for (span, color) in spans.into_iter().flatten() {
            if let (Some(before), Some(label)) = (
                screen.status.get(at..span.start),
                screen.status.get(span.clone()),
            ) {
                part(before, COMMENT, BAR)?;
                part(label, color, BAR)?;
                at = span.end;
            }
        }
        part(&screen.status[at..], COMMENT, BAR)?;
    }
    if let Some((x, y)) = input_cursor {
        paint!(
            canvas,
            Op::CursorShape(Cursor::Bar),
            Op::Position(x, y),
            Op::Show
        )?;
    } else if !screen.suppress_cursor
        && screen.overlay.is_none()
        && let Some((x, y)) = cursor
    {
        let style = match screen.mode_span.as_ref().map(|(_, mode)| mode) {
            Some(Mode::Normal | Mode::Visual) => Cursor::Block,
            _ => Cursor::Bar,
        };
        paint!(canvas, Op::CursorShape(style), Op::Position(x, y), Op::Show)?;
    }
    paint!(canvas, Op::Reset)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presentation::menu::{Role, Span};

    struct Recording {
        fg: Rgb,
        bg: Rgb,
        runs: Vec<(String, Rgb, Rgb)>,
        clears: Vec<Rgb>,
        cursor: Option<Cursor>,
        shown: bool,
    }

    impl Default for Recording {
        fn default() -> Self {
            Self {
                fg: TEXT,
                bg: BACKGROUND,
                runs: Vec::new(),
                clears: Vec::new(),
                cursor: None,
                shown: false,
            }
        }
    }

    impl Canvas for Recording {
        fn apply(&mut self, op: Op<'_>) -> io::Result<()> {
            match op {
                Op::Foreground(color) => self.fg = color,
                Op::Background(color) => self.bg = color,
                Op::Text(value) => self.runs.push((value.into_owned(), self.fg, self.bg)),
                Op::ClearLine => self.clears.push(self.bg),
                Op::CursorShape(shape) => self.cursor = Some(shape),
                Op::Show => self.shown = true,
                Op::Hide => self.shown = false,
                _ => {}
            }
            Ok(())
        }
    }

    #[test]
    fn column_value_is_accented_independently_of_mode_and_label() {
        let status = "09:05   EduSel    NORMAL   żółć   Ln 1/2 Col 17    F1 Help";
        let mode = status.find("NORMAL").unwrap();
        let col = status.find("17").unwrap();
        let screen = Screen {
            status: status.into(),
            mode_span: Some((mode..mode+6, Mode::Normal)),
            column_span: Some(col..col+2),
            ..Screen::default()
        };
        let mut canvas = Recording::default();
        draw(&mut canvas, &screen, Size { width: 100, height: 10 }).unwrap();
        assert!(canvas.runs.iter().any(|(t, fg, _)| t == "NORMAL" && *fg == NORMAL_MODE));
        assert!(canvas.runs.iter().any(|(t, fg, _)| t == "17" && *fg == STATUS_COLUMN));
        assert!(canvas.runs.iter().any(|(t, fg, _)| t.contains("Col ") && *fg == COMMENT));
        assert!(canvas.runs.iter().any(|(t, fg, _)| t.contains("09:05") && *fg == COMMENT));
    }

    #[test]
    fn ruler_overflow_is_shared_and_selection_wins() {
        use crate::presentation::layout::{Glyph, Row};
        let glyph = |x, value: &str, selected| Glyph {
            x, width: 1, text: value.into(), start: x as u64, end: x as u64 + 1, selected,
        };
        let row = Row {
            number: Some(1), glyphs: vec![glyph(0, "a", false), glyph(1, "b", false), glyph(2, "c", true)],
            current: true, end: 3, end_x: 3, cursor_x: None, clipped: false, editable: true,
        };
        let mut screen = Screen { gutter: 3, ruler: Some(1), rows: vec![row], ..Screen::default() };
        let size = Size { width: 12, height: 5 };
        let mut canvas = Recording::default();
        draw(&mut canvas, &screen, size).unwrap();
        assert!(canvas.runs.iter().any(|(t, _, bg)| t == "a" && *bg == CURRENT));
        assert!(canvas.runs.iter().any(|(t, _, bg)| t == "b" && *bg == RULER_CURRENT));
        assert!(canvas.runs.iter().any(|(t, _, bg)| t == "c" && *bg == SELECTED));
        assert!(canvas.clears.contains(&RULER));
        screen.ruler = None;
        let mut canvas = Recording::default();
        draw(&mut canvas, &screen, size).unwrap();
        assert!(!canvas.runs.iter().any(|(_, _, bg)| *bg == RULER || *bg == RULER_CURRENT));
        assert!(!canvas.clears.contains(&RULER) && !canvas.clears.contains(&RULER_CURRENT));
    }

    #[test]
    fn paint_uses_shared_marked_and_focused_picker_colors() {
        let screen = Screen {
            overlay: Some(vec!["Open".into(), "marked.txt".into()]),
            overlay_spans: vec![
                Span {
                    row: 1,
                    range: 0..10,
                    role: Role::PickerFocus,
                },
                Span {
                    row: 1,
                    range: 0..10,
                    role: Role::PickerMarked,
                },
            ],
            ..Screen::default()
        };
        let mut canvas = Recording::default();
        draw(
            &mut canvas,
            &screen,
            Size {
                width: 80,
                height: 24,
            },
        )
        .unwrap();
        assert!(canvas.runs.iter().any(|(text, fg, bg)| text == "marked.txt"
            && *fg == PICKER_MARKED
            && *bg == PICKER_FOCUS));
        assert!(!canvas.shown);
    }

    #[test]
    fn selected_command_and_read_only_focus_use_visible_background() {
        for role in [Role::Selected, Role::PickerFocus] {
            let screen = Screen {
                overlay: Some(vec!["Search".into(), "current".into(), "other".into()]),
                overlay_spans: vec![Span { row: 1, range: 0..7, role }],
                ..Screen::default()
            };
            let mut canvas = Recording::default();
            draw(&mut canvas, &screen, Size { width: 80, height: 24 }).unwrap();
            assert!(canvas.runs.iter().any(|(text, _, bg)| text == "current" && *bg == PICKER_FOCUS));
            assert!(canvas.runs.iter().any(|(text, _, bg)| text == "other" && *bg == WIDGET));
            assert_ne!(PICKER_FOCUS, WIDGET);
        }
    }

    #[test]
    fn paint_shows_input_cursor_but_not_empty_window_cursor() {
        let mut canvas = Recording::default();
        let size = Size {
            width: 80,
            height: 24,
        };
        let mut screen = Screen {
            suppress_cursor: true,
            ..Screen::default()
        };
        draw(&mut canvas, &screen, size).unwrap();
        assert!(!canvas.shown);
        screen.overlay = Some(vec!["Command: new".into()]);
        screen.overlay_input = Some((0, 9));
        screen.overlay_caret = Some(3);
        draw(&mut canvas, &screen, size).unwrap();
        assert!(canvas.shown);
        assert_eq!(canvas.cursor, Some(Cursor::Bar));
    }
}
