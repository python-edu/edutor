//! One shared cell painter. The hosts implement only drawing primitives.
use super::{
    frame::{Home, OverlayGeometry, Screen, overlay_geometry},
    layout::{Size, fit, input_window},
    menu::{row_background, text_color},
    theme::Rgb,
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

fn draw_home(canvas: &mut impl Canvas, home: &Home, size: Size, theme: &super::theme::Theme) -> io::Result<()> {
    let g = home.geometry(size);
    let base = if g.panel.is_some() { theme.widget } else { theme.background };
    if let Some(panel) = g.panel {
        let middle = " ".repeat(panel.width - 2);
        let edge = "─".repeat(panel.width - 2);
        paint!(canvas, Op::Position(panel.x, panel.y), background(base),
            foreground(theme.border), text(format!("┌{edge}┐")))?;
        for row in panel.y + 1..panel.y + panel.height - 1 {
            paint!(canvas, Op::Position(panel.x, row), text(format!("│{middle}│")))?;
        }
        paint!(canvas, Op::Position(panel.x, panel.y + panel.height - 1),
            text(format!("└{edge}┘")))?;
    }

    // Center heading and guidance independently of the action columns.
    let centered = |value: &str| {
        let value = fit(value, g.width);
        (g.x + (g.width - UnicodeWidthStr::width(value.as_str())) / 2, value)
    };
    if let Some(row) = g.title_row {
        let (x, title) = centered(Home::TITLE);
        paint!(canvas, Op::Position(x, row), background(base), foreground(theme.active_filename),
            Op::Bold(true), text(title), Op::Bold(false))?;
    }

    let padding = usize::from(g.panel.is_some());
    let inner = g.width.saturating_sub(2 * padding);
    for (i, item) in home.items.iter().enumerate().skip(g.first).take(g.count) {
        let row = g.item_row(i).expect("visible home item");
        let focused = i == home.focused;
        let bg = if focused { theme.picker_focus } else { base };
        let label_fg = if focused { theme.menu_selected } else { theme.text };
        let key_fg = if focused { theme.menu_selected } else { theme.command };
        let label = fit(&format!("{} {}", if focused { "›" } else { " " }, item.label), inner);
        let label_width = UnicodeWidthStr::width(label.as_str());
        let shortcut = fit(item.shortcut.as_str(), inner.saturating_sub(label_width + 2));
        let shortcut_width = UnicodeWidthStr::width(shortcut.as_str());

        // Paint the whole action row, including its padding, before the
        // columns. Focus has the same width for every action and profile.
        paint!(canvas, Op::Position(g.x, row), background(bg),
            foreground(label_fg), text(" ".repeat(g.width)),
            Op::Position(g.x + padding, row), text(label))?;
        if !shortcut.is_empty() {
            paint!(canvas, Op::Position(g.x + g.width - padding - shortcut_width, row),
                foreground(key_fg), text(shortcut))?;
        }
    }
    if let Some(row) = g.hint_row {
        let (x, hint) = centered(Home::HINT);
        paint!(canvas, Op::Position(x, row), background(base),
            foreground(theme.widget_text), text(hint))?;
    }
    Ok(())
}

pub fn draw(canvas: &mut impl Canvas, screen: &Screen, size: Size) -> io::Result<()> {
    if size.width == 0 || size.height == 0 {
        return Ok(());
    }
    let theme = &screen.theme;
    paint!(
        canvas,
        Op::Hide,
        foreground(theme.text),
        background(theme.background),
        Op::Position(0, 0),
        Op::ClearLine
    )?;
    for tab in &screen.tabs {
        paint!(canvas, Op::Position(tab.x, 0), foreground(theme.filename))?;
        if tab.active {
            paint!(
                canvas,
                foreground(theme.active_filename),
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
        let bg = if current { theme.current } else { theme.background };
        paint!(
            canvas,
            Op::Position(0, y),
            background(bg),
            foreground(theme.document_text),
            Op::ClearLine
        )?;
        let overflow = if current { theme.ruler_current } else { theme.ruler };
        let cell_bg = |x: usize| if screen.ruler.is_some_and(|limit| x >= limit) { overflow } else { bg };
        if let Some(limit) = screen.ruler {
            let from = screen.gutter.saturating_add(limit);
            if from < size.width {
                paint!(canvas, Op::Position(from, y), background(overflow),
                    Op::ClearLine, Op::Position(0, y), background(bg))?;
            }
        }
        // A continuous darker gutter uses the same palette as the ruler,
        // even when the ruler is disabled. Restore the text background
        // before any glyph is painted, including the first glyph.
        if screen.gutter > 0 {
            let digits = screen.gutter.saturating_sub(1);
            let label = row.and_then(|r| r.number).map_or_else(String::new, |n| n.to_string());
            let label = fit(&label, digits);
            paint!(canvas, background(overflow), foreground(theme.muted),
                text(format!("{label:>digits$} ")), foreground(theme.document_text), background(bg))?;
        }
        if let Some(row) = row {
            let mut x = 0;
            let mut glyph_bg = bg;
            let mut glyph_fg = theme.document_text;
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
                let hits = &screen.search_matches;
                let hit = hits.get(hits.partition_point(|r| r.end().get() <= glyph.start))
                    .is_some_and(|r| r.start().get() < glyph.end);
                let base_bg = cell_bg(glyph.x);
                let next_bg = match (glyph.selected, hit) {
                    // Preserve both semantic layers: soften only the selected
                    // cells that are also document-search matches.
                    (true, true) => theme.selected.midpoint(base_bg),
                    (true, false) => theme.selected,
                    (false, _) => base_bg,
                };
                if next_bg != glyph_bg {
                    glyph_bg = next_bg;
                    paint!(canvas, background(glyph_bg))?;
                }
                let next_fg = if hit { theme.document_match } else { theme.document_text };
                if next_fg != glyph_fg {
                    glyph_fg = next_fg;
                    paint!(canvas, foreground(glyph_fg))?;
                }
                paint!(canvas, text(glyph.text.as_str()))?;
                x = glyph.x + glyph.width;
            }
            if glyph_fg != theme.document_text { paint!(canvas, foreground(theme.document_text))?; }
            if row.clipped && x < size.width.saturating_sub(screen.gutter) {
                paint!(
                    canvas,
                    Op::Position(size.width - 1, y),
                    background(cell_bg(size.width.saturating_sub(screen.gutter + 1))),
                    foreground(theme.muted),
                    text("›"),
                    foreground(theme.document_text)
                )?;
            }
            if let Some(x) = row.cursor_x
                && screen.gutter + x < size.width
            {
                cursor = Some((screen.gutter + x, y));
            }
        }
    }
    if screen.overlay.is_none() && let Some(home) = &screen.home {
        draw_home(canvas, home, size, theme)?;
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
                background(theme.widget),
                foreground(theme.border),
                text(format!("┌{}┐", "─".repeat(width - 2)))
            )?;
        }
        for (i, line) in lines.iter().take(height).enumerate() {
            let padding = if border { 2 } else { 0 };
            let full_limit = width.saturating_sub(2 * (frame + padding));
            let preview = screen.overlay_preview.as_ref()
                .filter(|pane| (1..=pane.result_height).contains(&i));
            let limit = if preview.is_some() { geometry.preview_list_width() } else { full_limit };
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
                background(theme.widget),
                foreground(theme.border)
            )?;
            if border {
                paint!(canvas, text("│"))?;
            }
            paint!(
                canvas,
                foreground(if i == 0 || line.starts_with('[') && line.ends_with(']') {
                    theme.section
                } else {
                    theme.widget_text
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
                        foreground(theme.command),
                        text(&label[accent.clone()]),
                        foreground(theme.section),
                        text(&label[accent.end..])
                    )?;
                } else {
                    paint!(canvas, text(label))?;
                }
                paint!(
                    canvas,
                    background(if screen.overlay_selected_input { theme.selected } else { theme.current }),
                    foreground(theme.text),
                    text(value)
                )?;
                // Only a selected query needs its background restored before
                // padding. Ordinary fields already use theme.current.
                if screen.overlay_selected_input {
                    canvas.apply(background(theme.current))?;
                }
                paint!(
                    canvas,
                    text(" ".repeat(rest.saturating_sub(padding))),
                    background(theme.widget),
                    text(" ".repeat(rest.min(padding)))
                )?;
            } else if screen.overlay_mnemonics && i == 2 {
                for (n, ch) in visible.char_indices() {
                    if matches!(n, 0 | 7 | 17) {
                        paint!(
                            canvas,
                            foreground(theme.mnemonic),
                            Op::Bold(true),
                            text(ch.to_string()),
                            Op::Bold(false),
                            foreground(theme.widget_text)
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
                let row_bg = row_background(theme, &spans);
                if row_bg != theme.widget {
                    paint!(canvas, background(row_bg))?;
                }
                if spans.is_empty() {
                    paint!(canvas, text(visible.as_str()))?;
                } else {
                    // Emit each contiguous style run once. Selection and
                    // search highlighting are mutually exclusive.
                    let mut start = 0;
                    let mut color = theme.widget_text;
                    for (index, grapheme) in visible.grapheme_indices(true) {
                        let end = index + grapheme.len();
                        let next = text_color(theme, &spans, index..end);
                        if next != color {
                            paint!(canvas, foreground(color), text(&visible[start..index]))?;
                            start = index;
                            color = next;
                        }
                    }
                    paint!(canvas, foreground(color), text(&visible[start..]))?;
                }
                paint!(canvas, text(" ".repeat(rest)), background(theme.widget))?;
            }
            if border {
                paint!(canvas, foreground(theme.border), text("│"))?;
            }
            if let Some(pane) = preview {
                let left = geometry.preview_list_width();
                let budget = full_limit.saturating_sub(left + 2);
                let value = pane.lines.get(i - 1).map_or("", String::as_str);
                let visible = fit(value, budget);
                let remaining = budget.saturating_sub(UnicodeWidthStr::width(visible.as_str()));
                paint!(canvas, Op::Position(geometry.preview_x(), y + frame + i),
                    background(theme.widget), foreground(theme.border), text("│ "),
                    foreground(if i == 1 { theme.section } else { theme.widget_text }),
                    text(visible), text(" ".repeat(remaining + padding)))?;
            }
        }
        if border {
            paint!(
                canvas,
                Op::Position(x, y + height + 1),
                background(theme.widget),
                foreground(theme.border),
                text(format!("└{}┘", "─".repeat(width - 2)))
            )?;
        }
    }
    if size.height > 1 {
        paint!(
            canvas,
            Op::Position(0, size.height - 1),
            background(theme.bar),
            foreground(theme.text),
            Op::ClearLine
        )?;
        let mut remaining = size.width.saturating_sub(1);
        let mode_colors = |mode: Mode| match mode {
            Mode::Normal => theme.normal_mode,
            Mode::Insert => theme.insert_mode,
            Mode::Visual => theme.visual_mode,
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
            screen.column_span.as_ref().map(|span| (span, theme.status_column)),
            screen.clock_span.as_ref().map(|span| (span, theme.insert_mode)),
        ];
        for (span, color) in spans.into_iter().flatten() {
            if let (Some(before), Some(label)) = (
                screen.status.get(at..span.start),
                screen.status.get(span.clone()),
            ) {
                part(before, theme.comment, theme.bar)?;
                part(label, color, theme.bar)?;
                at = span.end;
            }
        }
        part(&screen.status[at..], theme.comment, theme.bar)?;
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
    use crate::presentation::theme::*;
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
    fn home_uses_theme_colors_and_a_full_width_focus_band() {
        use crate::presentation::frame::HomeItem;
        for name in ThemeName::NAMES {
            let theme = ThemeName::parse(name).unwrap().palette();
            let home = Home {
                items: [
                    HomeItem::new("Open file", ":o Tab"),
                    HomeItem::new("New file", ":new Enter"),
                    HomeItem::new("Tutorial", ":tutorial Enter"),
                    HomeItem::new("Help", "F1"),
                    HomeItem::new("Change profile", "F4"),
                ],
                focused: 2,
            };
            let size = Size { width: 80, height: 24 };
            let width = home.geometry(size).width;
            let screen = Screen { home: Some(home), theme, suppress_cursor: true, ..Screen::default() };
            let mut canvas = Recording::default();
            draw(&mut canvas, &screen, size).unwrap();
            let band = " ".repeat(width);
            assert_eq!(canvas.runs.iter().filter(|(t, _, bg)| t == &band && *bg == theme.picker_focus).count(), 1);
            assert!(canvas.runs.iter().any(|(t, fg, bg)| t == Home::TITLE
                && *fg == theme.active_filename && *bg == theme.widget));
            assert!(canvas.runs.iter().any(|(t, fg, bg)| t == ":o Tab"
                && *fg == theme.command && *bg == theme.widget));
            assert!(canvas.runs.iter().any(|(t, fg, bg)| t == ":tutorial Enter"
                && *fg == theme.menu_selected && *bg == theme.picker_focus));
            assert!(!canvas.shown);
        }
    }

    #[test]
    fn nondefault_theme_reaches_shared_painter_and_overlay() {
        let theme = ThemeName::EduLight.palette();
        let screen = Screen {
            theme,
            status: "Status".into(),
            overlay: Some(vec!["Preview".into(), "Selected".into()]),
            overlay_spans: vec![Span { row: 1, range: 0..8, role: Role::Selected }],
            ..Screen::default()
        };
        let mut canvas = Recording::default();
        draw(&mut canvas, &screen, Size { width: 80, height: 24 }).unwrap();
        assert!(canvas.clears.contains(&theme.background));
        assert!(canvas.runs.iter().any(|(t, fg, bg)| t == "Selected"
            && *fg == theme.menu_selected && *bg == theme.picker_focus));
        assert!(!canvas.clears.contains(&BACKGROUND));
    }

    #[test]
    fn column_value_is_accented_independently_of_mode_and_label() {
        let status = "EduSel    NORMAL   żółć   Ln 1/2 Col 17    09:05    F1 Help";
        let mode = status.find("NORMAL").unwrap();
        let col = status.find("17").unwrap();
        let clock = status.find("09:05").unwrap();
        let screen = Screen {
            status: status.into(),
            mode_span: Some((mode..mode+6, Mode::Normal)),
            column_span: Some(col..col+2),
            clock_span: Some(clock..clock+5),
            ..Screen::default()
        };
        let mut canvas = Recording::default();
        draw(&mut canvas, &screen, Size { width: 100, height: 10 }).unwrap();
        assert!(canvas.runs.iter().any(|(t, fg, _)| t == "NORMAL" && *fg == NORMAL_MODE));
        assert!(canvas.runs.iter().any(|(t, fg, _)| t == "17" && *fg == STATUS_COLUMN));
        assert!(canvas.runs.iter().any(|(t, fg, _)| t.contains("Col ") && *fg == COMMENT));
        assert!(canvas.runs.iter().any(|(t, fg, _)| t == "09:05" && *fg == INSERT_MODE));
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
        assert!(canvas.runs.iter().any(|(t, fg, bg)| t == "a" && *fg == DOCUMENT_TEXT && *bg == CURRENT));
        assert!(canvas.runs.iter().any(|(t, _, bg)| t == "b" && *bg == RULER_CURRENT));
        assert!(canvas.runs.iter().any(|(t, _, bg)| t == "c" && *bg == SELECTED));
        assert!(canvas.clears.contains(&RULER));
        screen.ruler = None;
        let mut canvas = Recording::default();
        draw(&mut canvas, &screen, size).unwrap();
        assert!(canvas.runs.iter().any(|(t, _, bg)| t.trim() == "1" && *bg == RULER_CURRENT));
        assert!(canvas.runs.iter().any(|(t, _, bg)| t == "b" && *bg == CURRENT));
        assert!(canvas.runs.iter().any(|(t, _, bg)| t == "c" && *bg == SELECTED));
        screen.gutter = 0;
        let mut canvas = Recording::default();
        draw(&mut canvas, &screen, size).unwrap();
        assert!(!canvas.runs.iter().any(|(_, _, bg)| *bg == RULER || *bg == RULER_CURRENT));
        assert!(!canvas.clears.contains(&RULER) && !canvas.clears.contains(&RULER_CURRENT));
    }

    #[test]
    fn document_matches_remain_visible_inside_selections_and_beyond_ruler() {
        use crate::presentation::layout::{Glyph, Row};
        use crate::text::ByteRange;
        for name in ThemeName::NAMES {
            let theme = ThemeName::parse(name).unwrap().palette();
            for current in [false, true] {
                let glyphs = (0..8).map(|x| Glyph {
                    x,
                    width: 1,
                    text: char::from(b'a' + x as u8).to_string(),
                    start: x as u64,
                    end: x as u64 + 1,
                    selected: x % 2 == 1,
                }).collect();
                let screen = Screen {
                    theme,
                    ruler: Some(4),
                    rows: vec![Row {
                        number: Some(1), glyphs, current, end: 8, end_x: 8,
                        cursor_x: None, clipped: false, editable: true,
                    }],
                    search_matches: vec![
                        ByteRange::from_bytes(2, 4).unwrap(),
                        ByteRange::from_bytes(6, 8).unwrap(),
                    ],
                    overlay: Some(vec!["Palette".into(), "MenuMatch".into()]),
                    overlay_spans: vec![Span { row: 1, range: 0..9, role: Role::Match }],
                    ..Screen::default()
                };
                let base = if current { theme.current } else { theme.background };
                let overflow = if current { theme.ruler_current } else { theme.ruler };
                let mut canvas = Recording::default();
                draw(&mut canvas, &screen, Size { width: 80, height: 24 }).unwrap();
                for (value, fg, bg) in [
                    ("a", theme.document_text, base),
                    ("b", theme.document_text, theme.selected),
                    ("c", theme.document_match, base),
                    ("d", theme.document_match, theme.selected.midpoint(base)),
                    ("e", theme.document_text, overflow),
                    ("f", theme.document_text, theme.selected),
                    ("g", theme.document_match, overflow),
                    ("h", theme.document_match, theme.selected.midpoint(overflow)),
                ] {
                    assert!(canvas.runs.iter().any(|(t, f, b)| t == value && *f == fg && *b == bg),
                        "{name}, current={current}, glyph={value}");
                }
                assert!(canvas.runs.iter().any(|(t, fg, _)| t == "MenuMatch" && *fg == theme.menu_match));
            }
        }
    }

    #[test]
    fn preview_content_is_clipped_and_not_selected_with_the_left_row() {
        use crate::presentation::frame::PreviewPane;
        let screen = Screen {
            overlay: Some(vec!["Open".into(), "selected.txt".into(), "".into(), "".into(), "Esc".into()]),
            overlay_fixed_width: Some(90),
            overlay_spans: vec![Span { row: 1, range: 0..12, role: Role::PickerFocus }],
            overlay_preview: Some(PreviewPane {
                lines: vec!["selected.txt".into(), "界".repeat(100)],
                result_height: 2,
            }),
            ..Screen::default()
        };
        let mut canvas = Recording::default();
        draw(&mut canvas, &screen, Size { width: 100, height: 24 }).unwrap();
        assert!(canvas.runs.iter().any(|(t, _, bg)| t == "selected.txt" && *bg == PICKER_FOCUS));
        assert!(canvas.runs.iter().any(|(t, _, bg)| t == "selected.txt" && *bg == WIDGET));
        assert!(canvas.runs.iter().any(|(t, _, bg)| t.starts_with('界')
            && *bg == WIDGET && UnicodeWidthStr::width(t.as_str()) <= 40));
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
    fn input_selection_colors_only_the_query_not_its_padding() {
        for selected in [false, true] {
            let screen = Screen {
                overlay: Some(vec!["Command: save".into()]),
                overlay_input: Some((0, 9)),
                overlay_selected_input: selected,
                ..Screen::default()
            };
            let mut canvas = Recording::default();
            draw(&mut canvas, &screen, Size { width: 80, height: 24 }).unwrap();
            let value = canvas.runs.iter().position(|(text, _, _)| text == "save").unwrap();
            let (_, fg, bg) = &canvas.runs[value];
            assert_eq!(*fg, TEXT);
            assert_eq!(*bg, if selected { SELECTED } else { CURRENT });
            let (padding, _, bg) = &canvas.runs[value + 1];
            assert!(!padding.is_empty() && padding.bytes().all(|b| b == b' '));
            assert_eq!(*bg, CURRENT);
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
