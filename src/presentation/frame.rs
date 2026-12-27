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
    pub home: Option<Home>,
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

/// Non-document start screen. The same geometry drives drawing and mouse hits.
pub struct HomeItem {
    pub label: &'static str,
    pub shortcut: String,
}

impl HomeItem {
    pub fn new(label: &'static str, shortcut: impl Into<String>) -> Self {
        Self { label, shortcut: shortcut.into() }
    }
}

pub struct Home {
    pub items: [HomeItem; 5],
    pub focused: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HomePanel {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

#[derive(Clone, Copy)]
pub struct HomeGeometry {
    // Action rows, independent of decorative frame and spacing.
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub first: usize,
    pub count: usize,
    pub group_spacing: bool,
    pub panel: Option<HomePanel>,
    pub title_row: Option<usize>,
    pub hint_row: Option<usize>,
}

impl HomeGeometry {
    pub fn item_row(self, index: usize) -> Option<usize> {
        (self.first..self.first + self.count).contains(&index)
            .then(|| {
                let offset = index - self.first;
                self.y + offset + if self.group_spacing { offset / 2 } else { 0 }
            })
    }
}

impl Home {
    pub const TITLE: &'static str = "E D U T O R";
    pub const HINT: &'static str = "↑ ↓ / Tab / Shift+Tab    Enter: run";

    pub fn geometry(&self, size: Size) -> HomeGeometry {
        let rows = size.rows();
        let label_width = self.items.iter()
            .map(|item| UnicodeWidthStr::width(item.label)).max().unwrap_or(0);
        let shortcut_width = self.items.iter()
            .map(|item| UnicodeWidthStr::width(item.shortcut.as_str())).max().unwrap_or(0);
        // Keep a stable minimum width across profiles. Expand for custom
        // shortcuts rather than moving the two columns when focus changes.
        let original = 56_usize.max(label_width + shortcut_width + 12);
        // 15% wider than the original panel, rounded to the closest cell.
        let preferred = original + (original * 15 + 50) / 100;
        if size.width >= 44 && rows >= 11 {
            let spacious = rows >= 15;
            // Pair file actions and learning actions. At cell-grid resolution
            // this reduces the action span from eight to six rows (25%),
            // keeping a gap between the groups.
            let height = if spacious { 15 } else { 11 };
            let width = preferred.min(size.width.saturating_sub(2));
            // Shift diagonally by fractions of the panel itself, not the
            // entire terminal. Keep it visible in smaller windows.
            let x = ((size.width - width) / 2).saturating_sub((width + 2) / 5).max(1);
            let y = 1 + ((rows - height) / 2).saturating_sub((height + 2) / 4);
            let panel = HomePanel { x, y, width, height };
            let inset = if spacious { 3 } else { 2 };
            return HomeGeometry {
                x: x + inset,
                y: y + if spacious { 4 } else { 3 },
                width: width - 2 * inset,
                first: 0,
                count: self.items.len(),
                group_spacing: spacious,
                panel: Some(panel),
                title_row: Some(y + if spacious { 2 } else { 1 }),
                hint_row: Some(y + height - if spacious { 3 } else { 2 }),
            };
        }
        // Tiny terminal: omit the frame and spacing, retaining a scrollable
        // list and every action through the keyboard, even at one row.
        let count = rows.min(self.items.len());
        let width = preferred.min(size.width);
        let first = crate::interaction::selection::visible_start(self.focused, self.items.len(), count);
        let y = 1 + (rows - count) / 2;
        HomeGeometry {
            x: (size.width - width) / 2,
            y,
            width,
            first,
            count,
            group_spacing: false,
            panel: None,
            title_row: (count > 0 && y > 1).then(|| y - 1),
            hint_row: (count > 0 && y + count < size.height.saturating_sub(1)).then_some(y + count),
        }
    }

    pub fn hit(&self, size: Size, column: usize, row: usize) -> Option<usize> {
        let g = self.geometry(size);
        if !(g.x..g.x + g.width).contains(&column) {
            return None;
        }
        (g.first..g.first + g.count).find(|&index| g.item_row(index) == Some(row))
    }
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

    fn home(focused: usize) -> Home {
        Home {
            items: [
                HomeItem::new("Open file", ":o Tab"),
                HomeItem::new("New file", ":new Enter"),
                HomeItem::new("Tutorial", ":tutorial Enter"),
                HomeItem::new("Help", "F1"),
                HomeItem::new("Change profile", "F4"),
            ],
            focused,
        }
    }

    #[test]
    fn home_panel_is_offset_and_only_action_rows_are_clickable() {
        let home = home(2);
        let size = Size { width: 160, height: 44 };
        let g = home.geometry(size);
        let panel = g.panel.unwrap();
        assert_eq!(panel.width, 64);
        assert_eq!(panel.height, 15);
        assert_eq!(panel.x, (size.width - panel.width) / 2 - 13);
        assert_eq!(panel.y, 1 + (size.rows() - panel.height) / 2 - 4);
        assert!(g.group_spacing);
        assert_eq!(g.item_row(4).unwrap() - g.item_row(0).unwrap(), 6);
        for i in 0..home.items.len() {
            let row = g.item_row(i).unwrap();
            assert_eq!(home.hit(size, g.x, row), Some(i));
            assert_eq!(home.hit(size, g.x + g.width - 1, row), Some(i));
            assert_eq!(home.hit(size, panel.x, row), None);
            let next = if i + 1 < home.items.len() && g.item_row(i + 1) == Some(row + 1) {
                Some(i + 1)
            } else { None };
            assert_eq!(home.hit(size, g.x, row + 1), next);
        }
        assert_eq!(home.hit(size, g.x, g.title_row.unwrap()), None);
        assert_eq!(home.hit(size, g.x, g.hint_row.unwrap()), None);
    }

    #[test]
    fn home_geometry_preserves_focus_when_the_window_is_small() {
        let home = home(4);
        for size in [
            Size { width: 1, height: 3 },
            Size { width: 20, height: 4 },
            Size { width: 40, height: 24 },
            Size { width: 44, height: 13 },
            Size { width: 80, height: 24 },
        ] {
            let g = home.geometry(size);
            assert!(g.x + g.width <= size.width);
            let row = g.item_row(home.focused).unwrap();
            assert!(row > 0 && row < size.height - 1);
            assert_eq!(home.hit(size, g.x, row), Some(home.focused));
            if let Some(panel) = g.panel {
                assert!(panel.x + panel.width <= size.width);
                assert!(panel.y + panel.height <= size.height - 1);
            }
        }
        let no_rows = home.geometry(Size { width: 20, height: 2 });
        assert_eq!(no_rows.count, 0);
        assert_eq!(no_rows.item_row(home.focused), None);
    }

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
