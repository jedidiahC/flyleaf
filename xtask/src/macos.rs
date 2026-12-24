//! `flyleaf.app`, in a disk image with a way into Applications.
use crate::{PROGRAMS, copy, copy_licences, run, version};
use anyhow::Result;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

pub const NAME: &str = "macos-arm64";
pub const TARGET: &str = "aarch64-apple-darwin";
/// The oldest macOS that PDFium runs on.
const OLDEST: &str = "13.0";
pub const BUILD_WITH: [(&str, &str); 1] = [("MACOSX_DEPLOYMENT_TARGET", OLDEST)];

/// Where the programs are, once laid out.
pub const PROGRAMS_IN: &str = "flyleaf.app/Contents/MacOS";

pub fn pack(built: &Path, stage: &Path) -> Result<Vec<PathBuf>> {
    let version = &version()?;
    let app = stage.join("flyleaf.app");
    let contents = app.join("Contents");
    for program in PROGRAMS {
        copy(built.join(program), contents.join("MacOS").join(program))?;
    }
    copy("vendor/pdfium/bin/libpdfium.dylib", contents.join("Frameworks/libpdfium.dylib"))?;
    copy("plugins", contents.join("Resources/plugins"))?;
    copy("assets/icon/flyleaf.icns", contents.join("Resources/flyleaf.icns"))?;
    copy_licences(&contents.join("Resources"))?;
    let info = fs::read_to_string("assets/macos/Info.plist")?.replace("VERSION", version).replace("OLDEST", OLDEST);
    fs::write(contents.join("Info.plist"), info)?;

    // Apple silicon won't run code without a signature. `-` is one with no name on it. What's inside
    // has to be signed before the app that holds it.
    for part in ["Frameworks/libpdfium.dylib", "MacOS/flyleaf-mcp", "MacOS/flyleaf-obsidian"] {
        sign(&contents.join(part))?;
    }
    sign(&app)?;
    run(Command::new("codesign").args(["--verify", "--deep", "--strict"]).arg(&app))?;

    std::os::unix::fs::symlink("/Applications", stage.join("Applications"))?;
    let image = stage.with_added_extension("dmg");
    run(Command::new("hdiutil")
        .args(["create", "-quiet", "-ov", "-format", "UDZO", "-fs", "HFS+", "-volname", "flyleaf", "-srcfolder"])
        .arg(stage)
        .arg(&image))?;
    Ok(vec![image])
}

fn sign(path: &Path) -> Result<()> {
    run(Command::new("codesign").args(["--force", "--sign", "-"]).arg(path))
}

/// Dragging the app to Applications is all there is to it, so there's nothing to try.
pub fn try_installer(_: &Path, _: &Path, _: impl Fn(&Path) -> Result<()>) -> Result<()> {
    Ok(())
}

pub fn screenshot(to: &Path) -> Result<()> {
    run(Command::new("screencapture").arg("-x").arg(to))
}
