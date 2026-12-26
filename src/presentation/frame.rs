//! Backend-independent cell-grid frame and overlay geometry.
use super::{
    layout::{Row, Size},
    menu::Span,
};
use crate::interaction::Mode;
use unicode_width::UnicodeWidthStr;

#[derive(Default)]
pub struct Screen {
    pub theme: super::theme::Theme,
    pub tabs: Vec<Tab>,
    pub status: String,
    pub help_start: usize,
    pub mode_span: Option<(std::ops::Range<usize>, Mode)>,
    pub column_span: Option<std::ops::Range<usize>>,
    pub clock_span: Option<std::ops::Range<usize>>,
    pub gutter: usize,
    /// Visible text cells before the darker overflow area; None disables it.
    pub ruler: Option<usize>,
    pub rows: Vec<Row>,
    pub search_matches: Vec<crate::text::ByteRange>,
    pub overlay: Option<Vec<String>>,
    /// A fixed outer width for overlays that must not resize while searching.
    pub overlay_fixed_width: Option<usize>,
    pub overlay_preview: Option<PreviewPane>,
    /// Row and byte length of the label preceding an editable input.
    pub overlay_input: Option<(usize, usize)>,
    pub overlay_accent: Option<std::ops::Range<usize>>,
    pub overlay_caret: Option<usize>,
    pub overlay_selected_input: bool,
    pub overlay_mnemonics: bool,
    pub overlay_spans: Vec<Span>,
    pub suppress_cursor: bool,
}

/// A read-only second pane; row zero and the footer remain full width.
pub struct PreviewPane {
    pub lines: Vec<String>,
    pub result_height: usize,
}

pub fn preview_width(size: Size) -> Option<usize> {
    (size.width >= 90 && size.height >= 12)
        .then(|| (size.width * 9 / 10).min(size.width.saturating_sub(4)))
}

pub struct Tab {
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
pub fn overlay_capacity(size: Size) -> usize {
    size.rows().saturating_sub(4).max(1).min(size.rows())
}

/// The outer widget rectangle; height counts content lines, not its border.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OverlayGeometry {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
    pub border: bool,
}

impl OverlayGeometry {
    pub fn frame(self) -> usize {
        usize::from(self.border)
    }

    pub fn preview_list_width(self) -> usize {
        let padding = if self.border { 2 } else { 0 };
        self.width.saturating_sub(2 * (self.frame() + padding)) / 2
    }

    pub fn preview_x(self) -> usize {
        self.x + self.frame() + (if self.border { 2 } else { 0 }) + self.preview_list_width()
    }

    /// Content rectangle used for hit testing; excludes the outer border.
    pub fn content_bounds(self) -> (usize, usize, usize, usize) {
        let frame = self.frame();
        (
            self.x + frame,
            self.y + frame,
            self.width.saturating_sub(2 * frame),
            self.height,
        )
    }
}

pub fn overlay_geometry(screen: &Screen, size: Size) -> Option<OverlayGeometry> {
    let lines = screen.overlay.as_ref()?;
    let width = screen.overlay_fixed_width.unwrap_or_else(|| {
        lines.iter()
            .map(|line| UnicodeWidthStr::width(line.as_str()))
            .max()
            .unwrap_or(1)
            .saturating_add(if screen.overlay_input.is_some() { 7 } else { 6 })
            .max(if screen.overlay_input.is_some() { size.width * 3 / 5 } else { 0 })
    }).min(size.width.saturating_sub(4).max(1));
    let border = width >= 8 && size.rows() >= 4;
    let height = lines.len().min(overlay_capacity(size));
    let frame = usize::from(border);
    let x = size.width.saturating_sub(width) / 2;
    let y = 1 + size.rows().saturating_sub(height + 2 * frame) / 2;
    Some(OverlayGeometry {
        x,
        y,
        width,
        height,
        border,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_geometry_is_shared_with_hit_testing() {
        let size = Size {
            width: 80,
            height: 24,
        };
        let mut screen = Screen::default();
        assert!(overlay_geometry(&screen, size).is_none());
        screen.overlay = Some(vec!["Command: ".into(), "界.txt".into()]);
        screen.overlay_input = Some((0, 9));
        let geometry = overlay_geometry(&screen, size).unwrap();
        assert_eq!(
            geometry,
            OverlayGeometry {
                x: 16,
                y: 10,
                width: 48,
                height: 2,
                border: true,
            }
        );
        assert_eq!(geometry.content_bounds(), (17, 11, 46, 2));
        let tiny = overlay_geometry(
            &screen,
            Size {
                width: 6,
                height: 3,
            },
        )
        .unwrap();
        assert!(!tiny.border);
        assert_eq!(tiny.content_bounds(), (2, 1, 2, 1));
    }

    #[test]
    fn overlay_is_bounded_by_available_rows() {
        let size = Size {
            width: 30,
            height: 12,
        };
        let screen = Screen {
            overlay: Some(vec!["item".into(); 50]),
            ..Screen::default()
        };
        let geometry = overlay_geometry(&screen, size).unwrap();
        assert_eq!(geometry.height, 6);
        assert_eq!(geometry.content_bounds().3, overlay_capacity(size));
    }
}
