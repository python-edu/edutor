//! Edu Dark: our original shared presentation, using the user-approved
//! palette values from the Flow Edu science theme (no borrowed editor code).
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
