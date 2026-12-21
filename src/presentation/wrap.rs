//! Shared visual row segmentation. No document mutation, frontend state,
//! or whole-file indexing. The caller supplies one bounded logical-line
//! window (without its line ending), starting at a grapheme boundary.
use super::layout::grapheme_width;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

pub use crate::interaction::settings::WrapMode;

/// Byte coordinates are relative to the supplied window; the caller adds
/// the document offset. Width is in display cells, not Unicode scalars.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    pub bytes: Range<usize>,
    pub cells: usize,
}

/// Lazy, constant-space segmentation. Every byte belongs to exactly one
/// segment, including whitespace. A single oversized grapheme is consumed
/// atomically even if a very narrow viewport cannot display it.
pub struct Segments<'a> {
    text: &'a str,
    width: usize,
    mode: WrapMode,
    at: usize,
    first: bool,
}

impl<'a> Segments<'a> {
    pub fn new(text: &'a str, width: usize, mode: WrapMode) -> Self {
        Self { text, width: width.max(1), mode, at: 0, first: true }
    }
}

impl Iterator for Segments<'_> {
    type Item = Segment;

    fn next(&mut self) -> Option<Segment> {
        if self.at == self.text.len() && !self.first {
            return None;
        }
        self.first = false;
        let start = self.at;
        let mut end = start;
        let mut cells = 0usize;
        let mut word_boundary = None;
        for (offset, g) in self.text[start..].grapheme_indices(true) {
            let width = grapheme_width(g, cells);
            if self.mode != WrapMode::Off && cells.saturating_add(width) > self.width {
                if end == start {
                    // Guarantee progress without splitting the grapheme.
                    end = start + offset + g.len();
                    cells = width;
                } else if self.mode == WrapMode::Word {
                    if let Some((boundary, boundary_cells)) = word_boundary {
                        end = boundary;
                        cells = boundary_cells;
                    }
                }
                break;
            }
            cells = cells.saturating_add(width);
            end = start + offset + g.len();
            if g.chars().all(char::is_whitespace) {
                word_boundary = Some((end, cells));
            }
        }
        self.at = end;
        Some(Segment { bytes: start..end, cells })
    }
}

/// A boundary shared by adjacent visual rows belongs to the later row.
/// The end of a logical line, however, belongs to its final segment.
/// This policy keeps the cursor from being drawn twice.
pub fn owns_caret(segment: &Segment, offset: usize, logical_end: Option<usize>) -> bool {
    segment.bytes.start <= offset
        && (offset < segment.bytes.end
            || (offset == segment.bytes.end && logical_end == Some(offset)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pieces(text: &str, width: usize, mode: WrapMode) -> Vec<&str> {
        Segments::new(text, width, mode)
            .map(|s| &text[s.bytes])
            .collect()
    }

    #[test]
    fn word_wrap_preserves_spaces_and_falls_back_for_long_words() {
        assert_eq!(pieces("alpha beta gamma", 8, WrapMode::Word),
            ["alpha ", "beta ", "gamma"]);
        assert_eq!(pieces("abcdefghij", 4, WrapMode::Word), ["abcd", "efgh", "ij"]);
        assert_eq!(pieces("alpha beta", 8, WrapMode::Char), ["alpha be", "ta"]);
    }

    #[test]
    fn off_empty_and_exact_fit_do_not_invent_rows() {
        assert_eq!(pieces("one two", 2, WrapMode::Off), ["one two"]);
        assert_eq!(pieces("", 0, WrapMode::Word), [""]);
        assert_eq!(pieces("abcdefgh", 4, WrapMode::Char), ["abcd", "efgh"]);
    }

    #[test]
    fn graphemes_and_tabs_use_the_same_cell_width_as_layout() {
        let text = "e\u{301}界🇵🇱\tA";
        assert_eq!(pieces(text, 1, WrapMode::Char), ["e\u{301}", "界", "🇵🇱", "\t", "A"]);
        let segments: Vec<_> = Segments::new("a\tbc", 4, WrapMode::Char).collect();
        assert_eq!(segments, [
            Segment { bytes: 0..2, cells: 4 },
            Segment { bytes: 2..4, cells: 2 },
        ]);
    }

    #[test]
    fn boundaries_assign_caret_once_and_final_empty_line_owns_its_caret() {
        let segments: Vec<_> = Segments::new("abcdefgh", 4, WrapMode::Char).collect();
        for offset in 0..=8 {
            assert_eq!(segments.iter().filter(|s| owns_caret(s, offset, Some(8))).count(), 1);
        }
        assert!(!owns_caret(&segments[0], 4, Some(8)));
        assert!(owns_caret(&segments[1], 4, Some(8)));
        assert!(!owns_caret(&segments[1], 8, None)); // bounded, not actual end
        let empty = Segments::new("", 4, WrapMode::Word).next().unwrap();
        assert!(owns_caret(&empty, 0, Some(0)));
    }

    #[test]
    fn bounded_prefix_is_lazy_and_all_bytes_reconstruct() {
        let text = "ab 界 e\u{301}\t🇵🇱 ".repeat(8192);
        for mode in [WrapMode::Word, WrapMode::Char] {
            for width in [1, 4, 17, 120] {
                let mut next = 0;
                for s in Segments::new(&text, width, mode) {
                    assert_eq!(s.bytes.start, next);
                    assert!(s.bytes.end > next);
                    assert!(text.is_char_boundary(s.bytes.end));
                    if s.cells > width {
                        assert_eq!(text[s.bytes.clone()].graphemes(true).count(), 1);
                    }
                    next = s.bytes.end;
                }
                assert_eq!(next, text.len());
            }
        }
        assert_eq!(Segments::new(&text, 4, WrapMode::Char).take(2).count(), 2);
    }
}
