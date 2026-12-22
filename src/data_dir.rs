use std::path::PathBuf;

/// Where flyleaf keeps its own files. `FLYLEAF_DATA` points a test copy somewhere else.
pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("FLYLEAF_DATA") {
        return dir.into();
    }
    let (new, old) = homes();
    // If the move below couldn't happen, carry on in the old place rather than start from nothing.
    if !new.exists() && old.exists() { old } else { new }
}

fn homes() -> (PathBuf, PathBuf) {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    (base.join("flyleaf"), base.join("folio"))
}

/// The app was called folio until December 2026. Bring its reading places along, once.
#[allow(dead_code)] // Only the app moves things; the MCP server just looks.
pub fn move_in() {
    let (new, old) = homes();
    if std::env::var_os("FLYLEAF_DATA").is_none()
        && !new.exists()
        && old.exists()
        && let Err(e) = std::fs::rename(&old, &new)
    {
        eprintln!("moving {} to {}: {e}", old.display(), new.display());
    }
}
