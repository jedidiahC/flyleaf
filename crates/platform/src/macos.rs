use objc2_app_kit::NSWorkspace;
use std::{
    env::home_dir,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};

/// What people call it, and the machine it's on.
pub const SYSTEM: &str = "macOS";
pub const COMPUTER: &str = "Mac";
/// The key held for shortcuts, ready to go in front of a letter.
pub const COMMAND: &str = "\u{2318}";
/// A font for code that's always there.
pub const MONOSPACE: &str = "Menlo";
/// Where a packaged flyleaf keeps its files, from the program's folder, `flyleaf.app/Contents/MacOS`.
pub(crate) const SHIPPED_IN: &[&str] = &["../Frameworks", "../Resources"];

/// "Reduce motion" is on in Accessibility settings.
pub fn wants_stillness() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

pub(crate) fn app_data() -> Option<PathBuf> {
    Some(home_dir()?.join("Library/Application Support"))
}

/// Where Obsidian lists its vaults.
pub fn obsidian_settings() -> Option<PathBuf> {
    Some(app_data()?.join("obsidian/obsidian.json"))
}

/// Where Calibre says its library is.
pub fn calibre_settings() -> Option<PathBuf> {
    Some(home_dir()?.join("Library/Preferences/calibre/global.py.json"))
}

/// Folders where books tend to live, and what to call the place each one is in.
///
/// Documents, Downloads and cloud drives are left out on purpose. Looking in each makes macOS ask for
/// permission, and a stack of those is a poor hello. Choosing one by hand gives permission by itself.
pub fn likely_libraries(home: &Path) -> Vec<(PathBuf, &'static str)> {
    ["Books", "Calibre Library"].map(|name| (home.join(name), "Your folder")).into()
}

/// None that can be looked in without asking first: see `likely_libraries`.
pub fn cloud_drives() -> Vec<PathBuf> {
    Vec::new()
}

/// Only Windows gives helpers a console window.
pub fn hide_console(_: &mut Command) {}

/// `open` starts it as if you had double-clicked it. A bare program, straight from a build, is started
/// in a group of its own, so closing the terminal that asked doesn't take it down.
pub(crate) fn from_desktop(exe: &Path) -> Command {
    match exe.ancestors().find(|dir| dir.extension().is_some_and(|e| e == "app")) {
        Some(app) => {
            let mut command = Command::new("/usr/bin/open");
            command.arg(app);
            command
        }
        None => {
            let mut command = Command::new(exe);
            command.process_group(0);
            command
        }
    }
}

/// The app is somewhere temporary, so its path isn't worth writing down. macOS runs a download from a
/// made-up folder until you move it out of where it landed.
pub fn will_move(exe: &Path) -> bool {
    exe.components().any(|part| part.as_os_str() == "AppTranslocation")
}

/// Which app opens books. Not something flyleaf offers on a Mac yet.
pub fn readers() -> Option<Vec<crate::Reader>> {
    None
}
pub fn choose_reader() {}
