//! The fonts and the icons that the app contains, and the game icons that
//! Riot puts on the PC.
//!
//! No artwork of Riot is in the app. [`GameIcons`] reads the icon file of each
//! game from the program data folder. A missing file gives no icon, and the
//! button then shows a text.

use std::borrow::Cow;
use std::path::Path;
use std::sync::Arc;

use bladesurge_core::riot::launch::Game;
use gpui::{AssetSource, Image, ImageFormat, SharedString};

use crate::config;

pub const ICON_ALERT: &str = "icons/alert.svg";
pub const ICON_CHECK: &str = "icons/check.svg";
pub const ICON_CLOSE: &str = "icons/close.svg";
pub const ICON_ELLIPSIS: &str = "icons/ellipsis.svg";
pub const ICON_MARK: &str = "icons/mark.svg";
pub const ICON_PENCIL: &str = "icons/pencil.svg";
pub const ICON_SETTINGS: &str = "icons/settings.svg";
pub const ICON_PLUS: &str = "icons/plus.svg";
pub const ICON_SPINNER: &str = "icons/spinner.svg";
pub const ICON_TRASH: &str = "icons/trash.svg";

const ICONS: [(&str, &[u8]); 10] = [
    (
        ICON_SETTINGS,
        include_bytes!("../assets/icons/settings.svg"),
    ),
    (ICON_ALERT, include_bytes!("../assets/icons/alert.svg")),
    (ICON_CHECK, include_bytes!("../assets/icons/check.svg")),
    (ICON_CLOSE, include_bytes!("../assets/icons/close.svg")),
    (
        ICON_ELLIPSIS,
        include_bytes!("../assets/icons/ellipsis.svg"),
    ),
    (ICON_PENCIL, include_bytes!("../assets/icons/pencil.svg")),
    (ICON_PLUS, include_bytes!("../assets/icons/plus.svg")),
    (ICON_TRASH, include_bytes!("../assets/icons/trash.svg")),
    (ICON_MARK, include_bytes!("../assets/icons/mark.svg")),
    (ICON_SPINNER, include_bytes!("../assets/icons/spinner.svg")),
];

/// The font files of Inter: regular, medium and semi bold.
pub fn fonts() -> Vec<Cow<'static, [u8]>> {
    vec![
        Cow::Borrowed(include_bytes!("../assets/fonts/Inter-Regular.ttf")),
        Cow::Borrowed(include_bytes!("../assets/fonts/Inter-Medium.ttf")),
        Cow::Borrowed(include_bytes!("../assets/fonts/Inter-SemiBold.ttf")),
    ]
}

/// The icons of the app, for GPUI.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        Ok(ICONS
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(ICONS
            .iter()
            .filter(|(name, _)| name.starts_with(path))
            .map(|(name, _)| SharedString::from(*name))
            .collect())
    }
}

/// The icons of the two games.
#[derive(Clone, Debug, Default)]
pub struct GameIcons {
    lol: Option<Arc<Image>>,
    valorant: Option<Arc<Image>>,
}

impl GameIcons {
    /// Read the icons from `%PROGRAMDATA%`.
    pub fn load(program_data: &Path) -> Self {
        let read = |product: &str| {
            let path = program_data
                .join(config::METADATA_PATH)
                .join(product)
                .join(format!("{product}.ico"));
            let size = std::fs::metadata(&path).ok()?.len();
            if size > config::GAME_ICON_MAX_LEN {
                return None;
            }
            let file = std::fs::read(&path).ok()?;
            let icon = one_icon(&file, config::GAME_ICON_SIZE)?;
            Some(Arc::new(Image::from_bytes(ImageFormat::Ico, icon)))
        };
        Self {
            lol: read(config::LOL_METADATA_NAME),
            valorant: read(config::VALORANT_METADATA_NAME),
        }
    }

    pub fn get(&self, game: Game) -> Option<Arc<Image>> {
        match game {
            Game::Lol => self.lol.clone(),
            Game::Valorant => self.valorant.clone(),
        }
    }
}

/// The length of the header of an icon file.
const HEADER_LEN: usize = 6;
/// The length of one entry of the directory of an icon file.
const ENTRY_LEN: usize = 16;

/// Make an icon file with only the picture of the size `wanted`.
///
/// An icon file holds the same picture in some sizes. The decoder takes the
/// largest one, and a large picture looks rough in a small button. A picture
/// with the correct size looks good. `None` means that the file has a wrong
/// structure or no picture of this size.
fn one_icon(file: &[u8], wanted: u8) -> Option<Vec<u8>> {
    let word = |at: usize| Some(u16::from_le_bytes(file.get(at..at + 2)?.try_into().ok()?));
    let long = |at: usize| {
        let value = u32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?);
        usize::try_from(value).ok()
    };
    if word(0)? != 0 || word(2)? != 1 {
        return None;
    }
    let entry_at = (0..usize::from(word(4)?))
        .map(|index| HEADER_LEN + index * ENTRY_LEN)
        .find(|at| file.get(*at) == Some(&wanted) && file.get(at + 1) == Some(&wanted))?;
    let length = long(entry_at + 8)?;
    let start = long(entry_at + 12)?;
    let picture = file.get(start..start.checked_add(length)?)?;

    let mut icon = vec![0, 0, 1, 0, 1, 0];
    icon.extend_from_slice(file.get(entry_at..entry_at + 12)?);
    icon.extend_from_slice(&((HEADER_LEN + ENTRY_LEN) as u32).to_le_bytes());
    icon.extend_from_slice(picture);
    Some(icon)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A synthetic icon file. Each picture is some equal bytes.
    fn icon_file(pictures: &[(u8, &[u8])]) -> Vec<u8> {
        let mut file = vec![0, 0, 1, 0, pictures.len() as u8, 0];
        let mut start = HEADER_LEN + ENTRY_LEN * pictures.len();
        for (size, bytes) in pictures {
            file.extend_from_slice(&[*size, *size, 0, 0, 1, 0, 32, 0]);
            file.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            file.extend_from_slice(&(start as u32).to_le_bytes());
            start += bytes.len();
        }
        for (_, bytes) in pictures {
            file.extend_from_slice(bytes);
        }
        file
    }

    #[test]
    fn one_icon_keeps_only_the_picture_of_the_size() {
        let file = icon_file(&[(0, &[1; 9]), (64, &[2; 5]), (32, &[3; 4])]);
        let icon = one_icon(&file, 64).expect("icon");
        assert_eq!(icon, icon_file(&[(64, &[2; 5])]));
    }

    #[test]
    fn a_damaged_icon_file_gives_no_icon() {
        let file = icon_file(&[(64, &[2; 5])]);
        assert!(one_icon(&file, 32).is_none(), "no picture of this size");
        assert!(one_icon(&file[..file.len() - 1], 64).is_none(), "too short");
        assert!(one_icon(&file[..10], 64).is_none());
        assert!(one_icon(&[], 64).is_none());
        let mut wrong = file;
        wrong[2] = 2;
        assert!(one_icon(&wrong, 64).is_none(), "a cursor, not an icon");
    }

    #[test]
    fn a_missing_folder_gives_no_icons() {
        let icons = GameIcons::load(Path::new(r"Z:\no-such-folder"));
        assert!(icons.get(Game::Lol).is_none());
        assert!(icons.get(Game::Valorant).is_none());
    }

    #[test]
    fn each_icon_of_the_app_loads() {
        for (name, _) in ICONS {
            assert!(Assets.load(name).expect("load").is_some(), "{name}");
        }
        assert!(Assets.load("icons/none.svg").expect("load").is_none());
        assert_eq!(Assets.list("icons/").expect("list").len(), ICONS.len());
    }
}
