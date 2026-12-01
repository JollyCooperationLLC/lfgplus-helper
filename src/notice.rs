//! What the helper says in a window, which it does only when the player has just opened it or just chose a folder:
//! while it doesn't know the WoW folder, when the chosen one holds no World of Warcraft, when a Mac app must be moved
//! first, and when it's opened again while already running. Otherwise it only ever speaks through its menu.

use crate::update;

/// Where the icon is, on this system.
#[cfg(windows)]
pub const WHERE_IT_LIVES: &str = "Its icon is in the notification area, at the right end of the taskbar. If you don't \
                                  see it, click the ^ arrow there.";
#[cfg(target_os = "macos")]
pub const WHERE_IT_LIVES: &str = "Its icon is in the menu bar, at the top of the screen.";
#[cfg(all(unix, not(target_os = "macos")))]
pub const WHERE_IT_LIVES: &str =
    "Its icon is in the system tray. On GNOME, tray icons need the AppIndicator extension.";

/// The title of the folder picker.
pub const CHOOSE_WOW: &str = "Choose your World of Warcraft folder";

/// The buttons of the window that asks for the folder.
pub const CHOOSE_FOLDER: &str = "Choose folder…";
pub const NOT_NOW: &str = "Not now";

/// Asks for the WoW folder, on a start that doesn't know it yet.
pub const NEED_WOW: &str = "LFG+ Helper needs your World of Warcraft folder, the one that holds _retail_ or _classic_. \
                            It uploads the endorsements it finds there and keeps your LFG+ data add-ons up to date.";

/// A Mac app still running from the disk image or Downloads, opened before it was moved.
pub const MOVE_IT: &str = "Drag LFG+ Helper to your Applications folder and open it from there, so it can start with \
                           your Mac.";

/// The folder the player picked holds no game.
pub fn no_wow_in(folder: &str) -> String {
    format!(
        "There's no World of Warcraft in {folder}. Choose the World of Warcraft folder itself, the one that holds \
         _retail_ or _classic_."
    )
}

/// Opened again while a helper runs. `running` is the running copy's version, `mine` this one's.
pub fn already_running(running: Option<&str>, mine: &str) -> String {
    let mut text = format!("LFG+ Helper is already running. {WHERE_IT_LIVES}");
    if running.is_some_and(|running| update::is_newer(mine, running)) {
        text.push_str(&format!(" To update it to {mine}, choose Quit in its menu, then open this file again."));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_which_folder_to_choose() {
        let text = no_wow_in("C:\\Games");
        assert!(text.starts_with("There's no World of Warcraft in C:\\Games. "));
        assert!(text.contains("_retail_"));
        assert!(MOVE_IT.ends_with("so it can start with your Mac."));
        assert!(NEED_WOW.starts_with("LFG+ Helper needs your World of Warcraft folder, the one that holds _retail_ "));
    }

    #[test]
    fn offers_the_update_only_when_this_copy_is_newer() {
        let plain = already_running(Some("2026.11.20.0"), "2026.11.20.0");
        assert!(plain.starts_with("LFG+ Helper is already running. Its icon is in the "));
        assert!(!plain.contains("update"));
        assert!(already_running(Some("2026.11.20.0"), "2026.11.21.0").contains("update it to 2026.11.21.0"));
        assert!(!already_running(Some("2026.11.21.0"), "2026.11.20.0").contains("update"));
        assert!(!already_running(None, "2026.11.21.0").contains("update"));
    }
}
