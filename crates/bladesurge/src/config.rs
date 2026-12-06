//! The times and the sizes of the app. All values are in this one place.

use std::time::Duration;

/// The width of the popup, in logical pixels.
pub const POPUP_WIDTH: f32 = 240.0;
/// The height of the popup, in logical pixels.
pub const POPUP_HEIGHT: f32 = 80.0;
/// The space between the popup and the edge of the work area or the icon.
pub const SCREEN_MARGIN: f32 = 8.0;
/// A click on the icon closes the popup by focus loss first. A click that
/// comes in this time after a close does not open the popup again.
pub const REOPEN_GUARD: Duration = Duration::from_millis(400);
/// The focus loss can come a moment before the tray event of the mouse-down.
/// A close this much before the mouse-down still counts as a close by this click.
pub const PRESS_MARGIN: Duration = Duration::from_millis(100);
/// The text of the tooltip of the tray icon.
pub const TOOLTIP: &str = "Bladesurge";
/// The name of the mutex that makes sure that only one instance runs.
pub const INSTANCE_MUTEX_NAME: &str = "Local\\Bladesurge.SingleInstance";
/// The name of the Windows Hello key of the vault.
pub const HELLO_KEY_NAME: &str = "Bladesurge";
/// The name of the app folder in `%LOCALAPPDATA%`.
pub const APP_DATA_DIR_NAME: &str = "Bladesurge";
/// The name of the vault file in the app folder.
pub const VAULT_FILE_NAME: &str = "vault.bsv";
/// The name of the file of the vault self-test, in the temp folder of the system.
pub const SELFTEST_FILE_NAME: &str = "bladesurge-selftest.bsv";
/// The name of the environment variable for the local app data folder.
pub const LOCAL_APP_DATA_VAR: &str = "LOCALAPPDATA";
