//! A zip of one folder, with everything side by side.
use crate::{PROGRAMS, copy, copy_licences, run};
use anyhow::Result;
use std::{
    path::{Path, PathBuf},
    process::Command,
};

pub const NAME: &str = "windows-x64";
pub const TARGET: &str = "x86_64-pc-windows-msvc";
pub const BUILD_WITH: [(&str, &str); 0] = [];

/// Where the programs are, once laid out.
pub const PROGRAMS_IN: &str = "";

pub fn pack(built: &Path, stage: &Path, _version: &str) -> Result<PathBuf> {
    for program in PROGRAMS {
        let exe = format!("{program}.exe");
        copy(built.join(&exe), stage.join(&exe))?;
    }
    copy("vendor/pdfium/bin/pdfium.dll", stage.join("pdfium.dll"))?;
    copy("plugins", stage.join("plugins"))?;
    copy("README.md", stage.join("README.md"))?;
    copy_licences(stage)?;

    let (dist, folder) = (stage.parent().unwrap_or(stage), stage.file_name().unwrap_or_default());
    let zip = stage.with_added_extension("zip");
    // Windows' own tar writes zips. The one Git brings along doesn't, so say which.
    let tar = Path::new(&std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32\\tar.exe");
    run(Command::new(tar).args(["-a", "-c", "-f"]).arg(&zip).arg("-C").arg(dist).arg(folder))?;
    Ok(zip)
}

pub fn screenshot(to: &Path) -> Result<()> {
    let script = "Add-Type -AssemblyName System.Windows.Forms, System.Drawing; \
        $s = [Windows.Forms.Screen]::PrimaryScreen.Bounds; $b = New-Object Drawing.Bitmap $s.Width, $s.Height; \
        [Drawing.Graphics]::FromImage($b).CopyFromScreen($s.Location, [Drawing.Point]::Empty, $s.Size); \
        $b.Save($env:SMOKE_SCREENSHOT)";
    run(Command::new("powershell").args(["-NoProfile", "-Command", script]).env("SMOKE_SCREENSHOT", to))
}
