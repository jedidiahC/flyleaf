//! What setup carries. `cargo xtask package` puts a zip of everything that goes beside flyleaf.exe on the
//! end of a copy of flyleaf.exe, then the zip's length and `MARK`. Windows ignores all that and runs the
//! program, which looks for it here.
use anyhow::{Context as _, Result};
use std::{
    fs::File,
    io::{Cursor, Read, Seek, SeekFrom, copy},
    path::{Path, PathBuf},
};
use zip::ZipArchive;

/// xtask/src/windows.rs writes the same.
const MARK: &[u8; 16] = b"flyleaf setup 01";
const FOOTER: u64 = 8 + MARK.len() as u64;

pub struct Payload {
    from: PathBuf,
    /// Where the program ends and the zip begins.
    program: u64,
    zip: u64,
}

impl Payload {
    /// What's on the end of this program, if anything is.
    pub fn find() -> Option<Self> {
        Self::on(&std::env::current_exe().ok()?)
    }

    fn on(path: &Path) -> Option<Self> {
        let mut file = File::open(path).ok()?;
        let end = file.seek(SeekFrom::End(0)).ok()?;
        file.seek(SeekFrom::Start(end.checked_sub(FOOTER)?)).ok()?;
        let mut footer = [0; FOOTER as usize];
        file.read_exact(&mut footer).ok()?;
        let (len, mark) = footer.split_at(8);
        if mark != MARK {
            return None;
        }
        let zip = u64::from_le_bytes(len.try_into().ok()?);
        Some(Self { from: path.to_path_buf(), program: end.checked_sub(FOOTER)?.checked_sub(zip)?, zip })
    }

    /// Lay everything out in `dir`, saying what's next and how far along it is, from 0 to 1. Returns the size
    /// of it all.
    pub fn unpack(&self, dir: &Path, mut say: impl FnMut(&str, f32)) -> Result<u64> {
        let mut file = File::open(&self.from)?;
        file.seek(SeekFrom::Start(self.program))?;
        let mut zip = Vec::with_capacity(self.zip as usize);
        (&mut file).take(self.zip).read_to_end(&mut zip)?;
        let mut zip = ZipArchive::new(Cursor::new(zip)).context("The installer is damaged. Download it again")?;
        let mut total = self.program;
        for i in 0..zip.len() {
            total += zip.by_index_raw(i)?.size();
        }

        std::fs::create_dir_all(dir)?;
        say("flyleaf.exe", 0.);
        file.seek(SeekFrom::Start(0))?;
        copy(&mut (&mut file).take(self.program), &mut File::create(dir.join("flyleaf.exe"))?)?;
        let mut done = self.program;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i)?;
            let name = entry.enclosed_name().context("The installer is damaged. Download it again")?;
            say(&name.to_string_lossy(), done as f32 / total as f32);
            let to = dir.join(&name);
            if entry.is_dir() {
                std::fs::create_dir_all(&to)?;
                continue;
            }
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent)?;
            }
            // Checked against its CRC as it's read, so a bad download stops here.
            done += copy(&mut entry, &mut File::create(&to)?)?;
        }
        Ok(total)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::io::Write;
    use zip::{ZipWriter, write::SimpleFileOptions};

    /// A setup program made of these files, after a pretend flyleaf.exe that only says `program`.
    pub fn setup(path: &Path, program: &str, files: &[(&str, &str)]) -> Payload {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, words) in files {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(words.as_bytes()).unwrap();
        }
        let zip = zip.finish().unwrap().into_inner();
        let all = [program.as_bytes(), &zip, &(zip.len() as u64).to_le_bytes(), MARK].concat();
        std::fs::write(path, all).unwrap();
        Payload::on(path).unwrap()
    }

    #[test]
    fn a_plain_program_carries_nothing() {
        assert!(Payload::find().is_none());
    }
}
