//! Original palettes for shared semantic GUI/TUI presentation.
//! Edu Dark retains the user-approved colors.
/// RGB components, independent of the chosen graphics or terminal backend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

const fn rgb(hex: u32) -> Rgb {
    Rgb {
        r: (hex >> 16) as u8,
        g: (hex >> 8) as u8,
        b: hex as u8,
    }
}
pub const BACKGROUND: Rgb = rgb(0x20242B);
pub const RULER: Rgb = rgb(0x1B1F25);
pub const RULER_CURRENT: Rgb = rgb(0x13171C);
pub const CURRENT: Rgb = rgb(0x171B20);
pub const TEXT: Rgb = rgb(0xC2C9D4);
// Slightly softer document glyphs; UI labels retain their existing colors.
pub const DOCUMENT_TEXT: Rgb = rgb(0xB2BAC6);
// Document search is independent of palette/help matching.
pub const DOCUMENT_MATCH: Rgb = rgb(0xF5C36A);
pub const MUTED: Rgb = rgb(0x8993A3);
pub const SELECTED: Rgb = rgb(0x405266);
pub const BAR: Rgb = rgb(0x303640);
pub const FILENAME: Rgb = rgb(0x95839B);
pub const WIDGET: Rgb = rgb(0x282D35);
pub const BORDER: Rgb = rgb(0x49515F);
pub const WIDGET_TEXT: Rgb = rgb(0xAAB3C0);
// Flow Edu tab_active foreground; the inactive label stays muted violet.
pub const ACTIVE_FILENAME_HEX: u32 = 0xA9AA92;
pub const ACTIVE_FILENAME: Rgb = rgb(ACTIVE_FILENAME_HEX);
// Muted olive, not the warning-yellow accent.
pub const SECTION: Rgb = rgb(0xA1A38B);
pub const NORMAL_MODE: Rgb = rgb(0xC6C8A8);
pub const INSERT_MODE: Rgb = rgb(0xA2C9E0);
pub const VISUAL_MODE: Rgb = rgb(0xD2BAD9);

pub const STATUS_COLUMN: Rgb = rgb(0xD6B38B);
pub const COMMENT: Rgb = rgb(0x848D88);
pub const COMMAND: Rgb = rgb(0xA2C9E0);

// Brighter filename-family violet for both columns of the selected result.
pub const MENU_SELECTED: Rgb = rgb(0xE1B9DD);
// Matching text is distinct in search focus only.
pub const MENU_MATCH: Rgb = rgb(0xD0D39D);

// Warm muted red for actionable confirmation mnemonics, not error styling.
pub const MNEMONIC: Rgb = rgb(0xE0A1A0);

// Independent picker focus and marked-file colors.
pub const PICKER_MARKED: Rgb = rgb(0xD6B477);
pub const PICKER_FOCUS: Rgb = rgb(0x3E4856);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThemeName {
    #[default]
    EduDark,
    ClassicDark,
    DarculaDark,
    EduLight,
    ClassicLight,
    WarmLight,
}
impl ThemeName {
    pub const NAMES: &[&str] = &["edu_dark", "classic_dark", "darcula_dark", "edu_light", "classic_light", "warm_light"];
    pub fn name(self) -> &'static str {
        match self {
            Self::EduDark => "edu_dark",
            Self::ClassicDark => "classic_dark",
            Self::DarculaDark => "darcula_dark",
            Self::EduLight => "edu_light",
            Self::ClassicLight => "classic_light",
            Self::WarmLight => "warm_light",
        }
    }
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "edu_dark" => Self::EduDark,
            "classic_dark" => Self::ClassicDark,
            "darcula_dark" => Self::DarculaDark,
            "edu_light" => Self::EduLight,
            "classic_light" => Self::ClassicLight,
            "warm_light" => Self::WarmLight,
            _ => return None,
        })
    }
    pub fn palette(self) -> Theme {
        match self {
            Self::EduDark => EDU_DARK,
            Self::ClassicDark => CLASSIC_DARK,
            Self::DarculaDark => DARCULA_DARK,
            Self::EduLight => EDU_LIGHT,
            Self::ClassicLight => CLASSIC_LIGHT,
            Self::WarmLight => WARM_LIGHT,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    pub background: Rgb,
    pub ruler: Rgb,
    pub ruler_current: Rgb,
    pub current: Rgb,
    pub text: Rgb,
    pub document_text: Rgb,
    pub document_match: Rgb,
    pub muted: Rgb,
    pub selected: Rgb,
    pub bar: Rgb,
    pub filename: Rgb,
    pub widget: Rgb,
    pub border: Rgb,
    pub widget_text: Rgb,
    pub active_filename: Rgb,
    pub section: Rgb,
    pub normal_mode: Rgb,
    pub insert_mode: Rgb,
    pub visual_mode: Rgb,
    pub status_column: Rgb,
    pub comment: Rgb,
    pub command: Rgb,
    pub menu_selected: Rgb,
    pub menu_match: Rgb,
    pub mnemonic: Rgb,
    pub picker_marked: Rgb,
    pub picker_focus: Rgb,
}
impl Theme {
    /// Keep the muted filename tone, adding a warm copper-brown accent.
    pub fn modal_cursor(self) -> Rgb {
        let blend = |a: u8, b: u8| ((2 * u16::from(a) + u16::from(b)) / 3) as u8;
        let a = self.active_filename;
        let b = self.status_column;
        Rgb { r: blend(a.r, b.r), g: blend(a.g, b.g), b: blend(a.b, b.b) }
    }
}

impl Default for Theme {
    fn default() -> Self { EDU_DARK }
}
pub const EDU_DARK: Theme = Theme {
    background: BACKGROUND,
    ruler: RULER,
    ruler_current: RULER_CURRENT,
    current: CURRENT,
    text: TEXT,
    document_text: DOCUMENT_TEXT,
    document_match: DOCUMENT_MATCH,
    muted: MUTED,
    selected: SELECTED,
    bar: BAR,
    filename: FILENAME,
    widget: WIDGET,
    border: BORDER,
    widget_text: WIDGET_TEXT,
    active_filename: ACTIVE_FILENAME,
    section: SECTION,
    normal_mode: NORMAL_MODE,
    insert_mode: INSERT_MODE,
    visual_mode: VISUAL_MODE,
    status_column: STATUS_COLUMN,
    comment: COMMENT,
    command: COMMAND,
    menu_selected: MENU_SELECTED,
    menu_match: MENU_MATCH,
    mnemonic: MNEMONIC,
    picker_marked: PICKER_MARKED,
    picker_focus: PICKER_FOCUS,
};
const CLASSIC_DARK: Theme = Theme {
    background: rgb(0x262626),
    ruler: rgb(0x202020),
    ruler_current: rgb(0x151515),
    current: rgb(0x1C1C1C),
    text: rgb(0xD2D2D2),
    document_text: rgb(0xC1C1C1),
    document_match: rgb(0xF5C36A),
    muted: rgb(0x999999),
    selected: rgb(0x3E5363),
    bar: rgb(0x363636),
    filename: rgb(0xA5A0AC),
    widget: rgb(0x303030),
    border: rgb(0x555555),
    widget_text: rgb(0xC2C2C2),
    active_filename: rgb(0xC0BDA9),
    section: rgb(0xA9AB9A),
    normal_mode: rgb(0xD0CDB5),
    insert_mode: rgb(0xA8CBE5),
    visual_mode: rgb(0xD8BDD8),
    status_column: rgb(0xE0B78A),
    comment: rgb(0x939D94),
    command: rgb(0xA8CBE5),
    menu_selected: rgb(0xE6CAEA),
    menu_match: rgb(0xD2DAA0),
    mnemonic: rgb(0xE5A6A1),
    picker_marked: rgb(0xE4C083),
    picker_focus: rgb(0x454B53),
};
const DARCULA_DARK: Theme = Theme {
    background: rgb(0x2A2B2C),
    ruler: rgb(0x242526),
    ruler_current: rgb(0x1D1E20),
    current: rgb(0x222324),
    text: rgb(0xC9C6BF),
    document_text: rgb(0xBCBAB3),
    document_match: rgb(0xF5C36A),
    muted: rgb(0x999990),
    selected: rgb(0x425568),
    bar: rgb(0x323437),
    filename: rgb(0xA99AB0),
    widget: rgb(0x303234),
    border: rgb(0x575B5F),
    widget_text: rgb(0xC1BEB6),
    active_filename: rgb(0xC5B99E),
    section: rgb(0xB8B59A),
    normal_mode: rgb(0xD3C4A2),
    insert_mode: rgb(0x9CBED5),
    visual_mode: rgb(0xCEB1D7),
    status_column: rgb(0xE1B184),
    comment: rgb(0x8F9D89),
    command: rgb(0xB1C6D9),
    menu_selected: rgb(0xE5BDDC),
    menu_match: rgb(0xD4D39B),
    mnemonic: rgb(0xE6A39B),
    picker_marked: rgb(0xDDB577),
    picker_focus: rgb(0x454B55),
};
const EDU_LIGHT: Theme = Theme {
    background: rgb(0xE8EBEF),
    ruler: rgb(0xDDE2E8),
    ruler_current: rgb(0xD1D7DF),
    current: rgb(0xD9DFE5),
    text: rgb(0x394450),
    document_text: rgb(0x38434F),
    document_match: rgb(0x81420D),
    muted: rgb(0x586577),
    selected: rgb(0xB9CADF),
    bar: rgb(0xD6DDE6),
    filename: rgb(0x68566F),
    widget: rgb(0xE0E5EC),
    border: rgb(0x8D99A8),
    widget_text: rgb(0x414D5A),
    active_filename: rgb(0x525B3D),
    section: rgb(0x515A3D),
    normal_mode: rgb(0x4C5637),
    insert_mode: rgb(0x315B7A),
    visual_mode: rgb(0x744E7E),
    status_column: rgb(0x80501E),
    comment: rgb(0x53665D),
    command: rgb(0x315B7A),
    menu_selected: rgb(0x713D73),
    menu_match: rgb(0x505E18),
    mnemonic: rgb(0x9B413D),
    picker_marked: rgb(0x80501E),
    picker_focus: rgb(0xC1CBD9),
};
const CLASSIC_LIGHT: Theme = Theme {
    background: rgb(0xF3F3F3),
    ruler: rgb(0xE6E6E6),
    ruler_current: rgb(0xD5D5D5),
    current: rgb(0xE2E2E2),
    text: rgb(0x30343A),
    document_text: rgb(0x383B40),
    document_match: rgb(0x81420D),
    muted: rgb(0x60666D),
    selected: rgb(0xB9CDE3),
    bar: rgb(0xDADDE2),
    filename: rgb(0x68566F),
    widget: rgb(0xEBEDF0),
    border: rgb(0x949CA7),
    widget_text: rgb(0x3F464F),
    active_filename: rgb(0x525A43),
    section: rgb(0x505B40),
    normal_mode: rgb(0x505B40),
    insert_mode: rgb(0x285B80),
    visual_mode: rgb(0x74477F),
    status_column: rgb(0x874910),
    comment: rgb(0x586657),
    command: rgb(0x285B80),
    menu_selected: rgb(0x783D78),
    menu_match: rgb(0x505D16),
    mnemonic: rgb(0xA03F37),
    picker_marked: rgb(0x874910),
    picker_focus: rgb(0xC7D2E0),
};
const WARM_LIGHT: Theme = Theme {
    background: rgb(0xF1EBDE),
    ruler: rgb(0xE5DCCB),
    ruler_current: rgb(0xD6CBB6),
    current: rgb(0xE4DBC9),
    text: rgb(0x403B33),
    document_text: rgb(0x494238),
    document_match: rgb(0x81420D),
    muted: rgb(0x6A6052),
    selected: rgb(0xD5C7AE),
    bar: rgb(0xE0D5C2),
    filename: rgb(0x795D72),
    widget: rgb(0xEBE2D3),
    border: rgb(0xA79B88),
    widget_text: rgb(0x4D4438),
    active_filename: rgb(0x5F5938),
    section: rgb(0x625A37),
    normal_mode: rgb(0x5C5736),
    insert_mode: rgb(0x365D72),
    visual_mode: rgb(0x795272),
    status_column: rgb(0x884C1E),
    comment: rgb(0x5B6850),
    command: rgb(0x365D72),
    menu_selected: rgb(0x783E70),
    menu_match: rgb(0x53601B),
    mnemonic: rgb(0xA04338),
    picker_marked: rgb(0x86501D),
    picker_focus: rgb(0xD8CCB7),
};

impl Rgb {
    /// Equal RGB blend, for showing a match inside a real selection.
    pub(super) fn midpoint(self, other: Self) -> Self {
        let channel = |a: u8, b: u8| ((u16::from(a) + u16::from(b)) / 2) as u8;
        Self {
            r: channel(self.r, other.r),
            g: channel(self.g, other.g),
            b: channel(self.b, other.b),
        }
    }

    pub fn hex(self) -> u32 {
        (u32::from(self.r) << 16) | (u32::from(self.g) << 8) | u32::from(self.b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn luminance(c: Rgb) -> f64 {
        let channel = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b)
    }

    #[test]
    fn home_labels_and_shortcuts_have_contrast_in_all_themes() {
        for name in ThemeName::NAMES {
            let theme = ThemeName::parse(name).unwrap().palette();
            for (fg, bg) in [
                (theme.text, theme.widget),
                (theme.command, theme.widget),
                (theme.active_filename, theme.widget),
                (theme.widget_text, theme.widget),
                (theme.menu_selected, theme.picker_focus),
                (theme.text, theme.background),
                (theme.command, theme.background),
                (theme.active_filename, theme.background),
                (theme.widget_text, theme.background),
            ] {
                let (a, b) = (luminance(fg), luminance(bg));
                assert!((a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5,
                    "{name}: {fg:?} / {bg:?}");
            }
        }
    }

    #[test]
    fn modal_cursor_has_a_subtle_tint_and_contrast_in_all_themes() {
        for name in ThemeName::NAMES {
            let theme = ThemeName::parse(name).unwrap().palette();
            let cursor = theme.modal_cursor();
            assert_ne!(cursor, theme.active_filename, "{name}");
            let (a, b) = (luminance(cursor), luminance(theme.background));
            assert!((a.max(b) + 0.05) / (a.min(b) + 0.05) >= 3.0, "{name}");
        }
        assert_eq!(EDU_DARK.modal_cursor().hex(), 0xB8AD8F);
    }

    #[test]
    fn document_matches_have_contrast_in_all_themes() {
        for name in ThemeName::NAMES {
            let theme = ThemeName::parse(name).unwrap().palette();
            assert_ne!(theme.document_match, theme.document_text, "{name}");
            assert_ne!(theme.document_match, theme.menu_match, "{name}");
            for base in [theme.background, theme.current, theme.ruler, theme.ruler_current] {
                let selected_match = theme.selected.midpoint(base);
                assert_ne!(selected_match, base, "{name}");
                assert_ne!(selected_match, theme.selected, "{name}");
                for bg in [base, selected_match] {
                    let (a, b) = (luminance(theme.document_match), luminance(bg));
                    assert!((a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5,
                        "{name}: {:?} / {bg:?}", theme.document_match);
                }
            }
        }
        // Widened arithmetic must not overflow on bright themes.
        assert_eq!(rgb(0xFFFFFF).midpoint(rgb(0xF1A302)), rgb(0xF8D180));
    }

    #[test]
    fn builtins_are_distinct_and_document_colors_are_readable() {
        let mut palettes = Vec::new();
        for name in ThemeName::NAMES {
            let id = ThemeName::parse(name).unwrap();
            assert_eq!(id.name(), *name);
            let p = id.palette();
            assert!(!palettes.contains(&p));
            palettes.push(p);
            for (fg, bg) in [(p.document_text, p.background), (p.document_text, p.ruler), (p.document_text, p.current), (p.document_text, p.selected), (p.widget_text, p.widget), (p.widget_text, p.picker_focus), (p.menu_match, p.picker_focus), (p.menu_selected, p.picker_focus)] {
                let (a, b) = (luminance(fg), luminance(bg));
                assert!((a.max(b) + 0.05) / (a.min(b) + 0.05) >= 3.0, "{name}: {fg:?} / {bg:?}");
            }
        }
        assert_eq!(Theme::default(), EDU_DARK);
    }
}
