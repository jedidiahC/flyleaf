//! Two ways to have the same folder: a zip to put anywhere, and an installer.
use crate::{PROGRAMS, copy, copy_licences, run};
use anyhow::{Result, ensure};
use std::{
    fs,
    io::{Cursor, Seek, Write},
    path::{Path, PathBuf},
    process::Command,
};
use zip::{ZipWriter, write::SimpleFileOptions};

pub const NAME: &str = "windows-x64";
pub const TARGET: &str = "x86_64-pc-windows-msvc";
pub const BUILD_WITH: [(&str, &str); 0] = [];

/// Where the programs are, once laid out.
pub const PROGRAMS_IN: &str = "";

/// Ends an installer. src/setup/payload.rs looks for the same.
const MARK: &[u8; 16] = b"flyleaf setup 01";

pub fn pack(built: &Path, stage: &Path) -> Result<Vec<PathBuf>> {
    for program in PROGRAMS {
        let exe = format!("{program}.exe");
        copy(built.join(&exe), stage.join(&exe))?;
    }
    copy("vendor/pdfium/bin/pdfium.dll", stage.join("pdfium.dll"))?;
    copy("plugins", stage.join("plugins"))?;
    copy("README.md", stage.join("README.md"))?;
    copy_licences(stage)?;

    let name = stage.file_name().unwrap_or_default().to_string_lossy();
    let portable = stage.with_added_extension("zip");
    fs::write(&portable, zip(stage, &format!("{name}/"), None)?)?;

    // flyleaf.exe with everything else on its end. It puts itself in place too, so it isn't in the zip.
    let rest = zip(stage, "", Some("flyleaf.exe"))?;
    let mut setup = fs::read(stage.join("flyleaf.exe"))?;
    setup.extend_from_slice(&rest);
    setup.extend_from_slice(&(rest.len() as u64).to_le_bytes());
    setup.extend_from_slice(MARK);
    let installer = installer(stage);
    fs::write(&installer, setup)?;
    Ok(vec![portable, installer])
}

fn installer(stage: &Path) -> PathBuf {
    stage.with_file_name(format!("{}-setup.exe", stage.file_name().unwrap_or_default().to_string_lossy()))
}

/// Everything in a folder, with `prefix` in front of each name, but not the file called `without`.
fn zip(folder: &Path, prefix: &str, without: Option<&str>) -> Result<Vec<u8>> {
    fn add<W: Write + Seek>(to: &mut ZipWriter<W>, folder: &Path, prefix: &str, without: Option<&str>) -> Result<()> {
        let mut entries = fs::read_dir(folder)?.collect::<Result<Vec<_>, _>>()?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.file_type()?.is_dir() {
                add(to, &entry.path(), &format!("{prefix}{name}/"), without)?;
            } else if without != Some(name.as_str()) {
                to.start_file(format!("{prefix}{name}"), SimpleFileOptions::default())?;
                to.write_all(&fs::read(entry.path())?)?;
            }
        }
        Ok(())
    }
    let mut to = ZipWriter::new(Cursor::new(Vec::new()));
    add(&mut to, folder, prefix, without)?;
    Ok(to.finish()?.into_inner())
}

/// Install it somewhere of its own, away from the real Start menu and registry, twice over as an update
/// would, and hand the installed programs to `check`. Then see that uninstalling leaves nothing.
pub fn try_installer(stage: &Path, scratch: &Path, check: impl Fn(&Path) -> Result<()>) -> Result<()> {
    let home = scratch.join(format!("installed-{}", std::process::id()));
    let quietly = |program: &Path, args: &[&str]| {
        run(Command::new(program).args(args).env("FLYLEAF_SETUP", &home).env("FLYLEAF_DATA", scratch.join("setup-data")))
    };
    let setup = std::path::absolute(installer(stage))?;
    quietly(&setup, &["--quiet"])?;
    quietly(&setup, &["--quiet"])?;
    let programs = home.join("Programs/flyleaf");
    ensure!(home.join("Start/flyleaf.lnk").is_file(), "it isn't in the Start menu");
    check(&programs)?;
    quietly(&programs.join("flyleaf.exe"), &["--uninstall", "--quiet"])?;
    ensure!(!programs.exists(), "uninstalling left {}", programs.display());
    ensure!(!home.join("Start/flyleaf.lnk").exists(), "uninstalling left it in the Start menu");
    println!("the installer put flyleaf in, updated it and took it off again");
    Ok(())
}

pub fn screenshot(to: &Path) -> Result<()> {
    let script = "Add-Type -AssemblyName System.Windows.Forms, System.Drawing; \
        $s = [Windows.Forms.Screen]::PrimaryScreen.Bounds; $b = New-Object Drawing.Bitmap $s.Width, $s.Height; \
        [Drawing.Graphics]::FromImage($b).CopyFromScreen($s.Location, [Drawing.Point]::Empty, $s.Size); \
        $b.Save($env:SMOKE_SCREENSHOT)";
    run(Command::new("powershell").args(["-NoProfile", "-Command", script]).env("SMOKE_SCREENSHOT", to))
}
