//! Edu Dark: our original terminal presentation, using the user-approved
//! palette values from the Flow Edu science theme (no borrowed editor code).
use crossterm::style::Color;
const fn rgb(hex: u32) -> Color {
    Color::Rgb {
        r: (hex >> 16) as u8,
        g: (hex >> 8) as u8,
        b: hex as u8,
    }
}
pub(super) const BACKGROUND: Color = rgb(0x20242B);
pub(super) const CURRENT: Color = rgb(0x171B20);
pub(super) const TEXT: Color = rgb(0xC2C9D4);
pub(super) const MUTED: Color = rgb(0x8993A3);
pub(super) const SELECTED: Color = rgb(0x405266);
pub(super) const BAR: Color = rgb(0x303640);
pub(super) const FILENAME: Color = rgb(0x95839B);
pub(super) const WIDGET: Color = rgb(0x282D35);
pub(super) const BORDER: Color = rgb(0x49515F);
pub(super) const WIDGET_TEXT: Color = rgb(0xAAB3C0);
// Flow Edu tab_active foreground; the inactive label stays muted violet.
pub(super) const ACTIVE_FILENAME_HEX: u32 = 0xA9AA92;
pub(super) const ACTIVE_FILENAME: Color = rgb(ACTIVE_FILENAME_HEX);
// Muted olive, not the warning-yellow accent.
pub(super) const SECTION: Color = rgb(0xA1A38B);
pub(super) const NORMAL_MODE: Color = rgb(0xC6C8A8);
pub(super) const INSERT_MODE: Color = rgb(0xA2C9E0);
pub(super) const VISUAL_MODE: Color = rgb(0xD2BAD9);

pub(super) const COMMENT: Color = rgb(0x848D88);
pub(super) const COMMAND: Color = rgb(0xA2C9E0);

// Brighter filename-family violet for both columns of the selected result.
pub(super) const MENU_SELECTED: Color = rgb(0xE1B9DD);
// Matching text is distinct in search focus only.
pub(super) const MENU_MATCH: Color = rgb(0xC6C8A8);

// Warm muted red for actionable confirmation mnemonics, not error styling.
pub(super) const MNEMONIC: Color = rgb(0xE0A1A0);

// Independent picker focus and marked-file colors.
pub(super) const PICKER_MARKED: Color = rgb(0xD6B477);
pub(super) const PICKER_FOCUS: Color = rgb(0x353C48);
