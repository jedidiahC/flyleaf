pub mod install;

pub use install::{choose_reader, readers};
use std::{
    env::var_os,
    ffi::c_void,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};

/// What people call it, and the machine it's on.
pub const SYSTEM: &str = "Windows";
pub const COMPUTER: &str = "PC";
/// The key held for shortcuts, ready to go in front of a letter.
pub const COMMAND: &str = "Ctrl ";
/// A font for code that's always there.
pub const MONOSPACE: &str = "Consolas";
/// Where a packaged flyleaf keeps its files, from the program's folder: all together.
pub(crate) const SHIPPED_IN: &[&str] = &[""];

#[link(name = "user32")]
unsafe extern "system" {
    fn SystemParametersInfoW(action: u32, param: u32, data: *mut c_void, flags: u32) -> i32;
}

/// "Animation effects" is off in Settings.
pub fn wants_stillness() -> bool {
    const GET_CLIENT_AREA_ANIMATION: u32 = 0x1042;
    let mut on = 1i32;
    let ok = unsafe { SystemParametersInfoW(GET_CLIENT_AREA_ANIMATION, 0, (&raw mut on).cast(), 0) };
    ok != 0 && on == 0
}

pub(crate) fn app_data() -> Option<PathBuf> {
    var_os("LOCALAPPDATA").map(PathBuf::from)
}

fn roaming(file: &str) -> Option<PathBuf> {
    Some(PathBuf::from(var_os("APPDATA")?).join(file))
}

/// Where Obsidian lists its vaults.
pub fn obsidian_settings() -> Option<PathBuf> {
    roaming("obsidian/obsidian.json")
}

/// Where Calibre says its library is.
pub fn calibre_settings() -> Option<PathBuf> {
    roaming("calibre/global.py.json")
}

/// Folders where books tend to live, and what to call the place each one is in.
pub fn likely_libraries(home: &Path) -> Vec<(PathBuf, &'static str)> {
    [
        ("Books", "Your folder"),
        ("Calibre Library", "Your folder"),
        ("Documents", "This PC"),
        ("Documents/Books", "Documents"),
        ("Documents/Calibre Library", "Documents"),
        ("OneDrive/Documents", "OneDrive"),
        ("OneDrive/Books", "OneDrive"),
        ("Downloads", "This PC"),
    ]
    .map(|(path, place)| (home.join(path), place))
    .into()
}

/// Anywhere Google Drive might be. It picks its own letter.
pub fn cloud_drives() -> Vec<PathBuf> {
    ('D'..='Z').map(|letter| PathBuf::from(format!("{letter}:\\My Drive"))).collect()
}

/// Keep a helper's console window from flashing up.
pub fn hide_console(command: &mut Command) {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

/// Explorer starts it as if you had double-clicked it.
pub(crate) fn from_desktop(exe: &Path) -> Command {
    let mut command = Command::new("explorer.exe");
    command.arg(exe);
    command
}

/// The app is somewhere temporary, so its path isn't worth writing down.
pub fn will_move(_: &Path) -> bool {
    false
}
