//! Everything flyleaf asks of the operating system, for the app and the programs beside it.
//!
//! `windows.rs` and `macos.rs` answer the same questions under the same names, so nothing else has to
//! know which it's on. The window's own edges need GPUI and live in the app, in `app::frame`.

#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod os;
#[cfg(windows)]
#[path = "windows/mod.rs"]
mod os;
#[cfg(not(any(windows, target_os = "macos")))]
compile_error!("flyleaf runs on Windows and macOS. A new system needs its own file beside crates/platform/src/macos.rs.");

mod data_dir;

pub use data_dir::{data_dir, move_in};
pub use os::{
    COMMAND, COMPUTER, MONOSPACE, SYSTEM, calibre_settings, cloud_drives, hide_console, likely_libraries,
    choose_reader, obsidian_settings, readers, will_move, wants_stillness,
};
/// Being installed on a PC. A Mac app is only ever dragged into place.
#[cfg(windows)]
pub use os::install;

/// One kind of book, and the app the system opens it with.
#[derive(Clone, Debug, PartialEq)]
pub struct Reader {
    /// "PDFs".
    pub kind: &'static str,
    /// What the app is called, if there is one.
    pub app: Option<String>,
    pub ours: bool,
}

use std::{
    io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// A program that sits next to this one, by its name without `.exe`.
pub fn sibling(program: &str) -> io::Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name(format!("{program}{}", std::env::consts::EXE_SUFFIX)))
}

/// Something that comes with flyleaf: where the packaged app keeps it, or in the checkout it was built in.
pub fn shipped(name: impl AsRef<Path>, in_checkout: impl AsRef<Path>) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let here = exe.parent()?;
    let packaged = os::SHIPPED_IN.iter().map(|dir| here.join(dir).join(&name));
    let checkout = here.ancestors().find(|dir| dir.join("Cargo.toml").is_file()).map(|dir| dir.join(in_checkout));
    packaged.chain(checkout).find(|path| path.exists())
}

/// Start the app so that it outlives whoever asked for it.
pub fn start_app(exe: &Path) -> io::Result<()> {
    // Handing it to the desktop would lose the variable that points a test copy at its own data.
    let test_copy = std::env::var_os("FLYLEAF_DATA").is_some();
    let mut command = if test_copy { Command::new(exe) } else { os::from_desktop(exe) };
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_checkout_finds_its_own_files() {
        assert!(shipped("plugins", "plugins").is_some_and(|dir| dir.join("obsidian/plugin.json").is_file()));
        assert_eq!(shipped("no-such-thing", "no-such-thing"), None);
    }
}
