//! The colours, the sizes and the times of the popup. The list is in
//! `DESIGN.md`, sections 2 to 5. A view uses a name, not a value.

use std::time::Duration;

pub const FONT: &str = "Inter";

// The colours, as 0xRRGGBB.
pub const BG_CANVAS: u32 = 0x0C0D0F;
pub const BG_PANEL: u32 = 0x1A1B1E;
pub const BG_HOVER: u32 = 0x24262A;
pub const BG_CONTROL: u32 = 0x2D3035;
pub const BG_CONTROL_HOVER: u32 = 0x3A3D44;
pub const BG_CONTROL_PRESSED: u32 = 0x24262A;
pub const BG_PRIMARY: u32 = 0xECEEF1;
pub const BG_PRIMARY_HOVER: u32 = 0xFFFFFF;
pub const BG_PRIMARY_PRESSED: u32 = 0xD3D6DB;
pub const BG_ALERT: u32 = 0x3B2322;
pub const BG_ALERT_HOVER: u32 = 0x4C2B29;
pub const TEXT_PRIMARY: u32 = 0xECEEF1;
pub const TEXT_SECONDARY: u32 = 0xB6BAC2;
pub const TEXT_MUTED: u32 = 0x91959E;
pub const TEXT_ON_PRIMARY: u32 = 0x1A1B1E;
pub const TEXT_ALERT: u32 = 0xF58478;
pub const BORDER_DEFAULT: u32 = 0x2D3035;
pub const BORDER_STRONG: u32 = 0x4C5059;
pub const BORDER_FOCUS: u32 = 0xFFFFFF;
pub const BORDER_ALERT: u32 = 0xF58478;

// The opacity of the parts that are off.
pub const OPACITY_DIM_ROW: f32 = 0.4;
/// A button or a text field that is off.
pub const OPACITY_DISABLED: f32 = 0.4;
pub const OPACITY_DISABLED_ICON: f32 = 0.35;

// The text sizes and the line heights.
pub const TEXT_SIZE: f32 = 13.0;
pub const TEXT_LINE: f32 = 20.0;
pub const SMALL_SIZE: f32 = 12.0;
pub const SMALL_LINE: f32 = 16.0;

// The sizes, in logical pixels.
pub const POPUP_WIDTH: f32 = 320.0;
pub const BAR_HEIGHT: f32 = 40.0;
pub const ROW_HEIGHT: f32 = 36.0;
pub const SWITCH_WIDTH: f32 = 32.0;
pub const SWITCH_HEIGHT: f32 = 18.0;
pub const SWITCH_THUMB: f32 = 12.0;
pub const CONTROL_HEIGHT: f32 = 28.0;
pub const GAME_ICON: f32 = 20.0;
pub const ICON: f32 = 16.0;
/// The width of an icon button.
pub const CLOSE_WIDTH: f32 = 24.0;
pub const FIELD_HEIGHT: f32 = 32.0;
pub const CARET_WIDTH: f32 = 1.0;
pub const MENU_WIDTH: f32 = 152.0;
/// Two commands, the space around them and the line.
pub const MENU_HEIGHT: f32 = 66.0;
/// The space between the right edge of the popup and the account menu.
pub const MENU_RIGHT: f32 = 74.0;
pub const SPACE_MESSAGE: f32 = 16.0;
pub const SPACE_BAR: f32 = 12.0;
pub const SPACE: f32 = 8.0;
pub const SPACE_LIST: f32 = 6.0;
pub const SPACE_CONTROL: f32 = 4.0;
pub const SPACE_ROW: f32 = 2.0;
pub const RADIUS_POPUP: f32 = 8.0;
pub const RADIUS_CONTROL: f32 = 4.0;
pub const STEP_HEIGHT: f32 = 2.0;
pub const FOCUS_RING: f32 = 1.5;
pub const FOCUS_GAP: f32 = 2.0;
/// The list shows this many rows. Then it scrolls.
pub const MAX_ROWS: usize = 8;

/// One turn of the progress ring.
pub const SPINNER_TURN: Duration = Duration::from_millis(900);
/// The popup closes this long after a good result.
pub const DONE_CLOSE: Duration = Duration::from_secs(2);

/// The height of the list with this many accounts.
pub fn list_height(rows: usize) -> f32 {
    let rows = rows.clamp(1, MAX_ROWS) as f32;
    rows * ROW_HEIGHT + (rows - 1.0) * SPACE_ROW + 2.0 * SPACE_LIST
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_has_the_height_of_the_drawing() {
        assert_eq!(list_height(3), 124.0);
        assert_eq!(list_height(20), list_height(MAX_ROWS));
    }
}
