//! Putting the files in place and taking them away. An update either happens whole or not at all, and
//! nothing is deleted that flyleaf didn't put there.
use crate::setup::payload::Payload;
use anyhow::{Context as _, Result};
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
    thread::sleep,
    time::Duration,
};

/// What we put in the folder, one name to a line, so that's all we ever remove.
const LIST: &str = "installed.txt";

/// Put it all in `dir`, over whatever version is there. Returns its size.
pub fn put(payload: &Payload, dir: &Path, say: impl FnMut(&str, f32)) -> Result<u64> {
    let beside = dir.parent().context("nowhere to install to")?;
    fs::create_dir_all(beside).with_context(|| format!("Windows won\u{2019}t let flyleaf into {}", beside.display()))?;
    sweep(beside);
    let new = aside(beside, "new");
    let done = payload.unpack(&new, say).and_then(|bytes| {
        let mut names = names_in(&new)?;
        names.insert(LIST.into());
        fs::write(new.join(LIST), names.iter().map(|n| format!("{n}\n")).collect::<String>())?;
        swap(&new, dir, &aside(beside, "old"), &names)?;
        Ok(bytes)
    });
    let _ = fs::remove_dir_all(&new);
    sweep(beside);
    done
}

/// Move the old files out and the new ones in. If anything won't move, everything goes back.
fn swap(new: &Path, dir: &Path, old: &Path, names: &BTreeSet<String>) -> Result<()> {
    fs::create_dir_all(dir)?;
    fs::create_dir_all(old)?;
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    let had: BTreeSet<String> = listed(dir).union(names).cloned().collect();
    let out = had.iter().map(|name| (dir.join(name), old.join(name))).filter(|m| m.0.exists());
    let moves: Vec<_> = out.chain(names.iter().map(|name| (new.join(name), dir.join(name)))).collect();
    for (from, to) in moves {
        if let Err(e) = shift(&from, &to) {
            for (from, to) in moved.into_iter().rev() {
                let _ = shift(&to, &from);
            }
            let name = from.file_name().unwrap_or_default().to_string_lossy().into_owned();
            return Err(e).with_context(|| format!("{name} wouldn\u{2019}t move, so nothing was changed"));
        }
        moved.push((from, to));
    }
    Ok(())
}

/// Take away what we put in `dir`, and `dir` too if that empties it. A program that's still running can't
/// be deleted, not even this one, but it can be moved. Returns the folder holding any of those.
pub fn take_away(dir: &Path, mut say: impl FnMut(&str, f32)) -> Result<Option<PathBuf>> {
    let beside = dir.parent().context("nowhere to remove it from")?;
    let old = aside(beside, "old");
    fs::create_dir_all(&old)?;
    // The program goes last, so if something won't budge you can still try again.
    let mut names: Vec<String> = listed(dir).into_iter().filter(|name| dir.join(name).exists()).collect();
    names.sort_by_key(|name| (name == LIST, name == "flyleaf.exe"));
    for (i, name) in names.iter().enumerate() {
        say(name, i as f32 / names.len() as f32);
        shift(&dir.join(name), &old.join(name)).with_context(|| format!("{name} is in use by something else"))?;
    }
    let _ = fs::remove_dir(dir);
    sweep(beside);
    Ok(old.exists().then_some(old))
}

/// Clear out what earlier runs had to leave because it was in use.
fn sweep(beside: &Path) {
    for entry in fs::read_dir(beside).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with(ASIDE) {
            empty(&entry.path());
        }
    }
}

/// Delete as much as can be: one busy file shouldn't save the rest.
fn empty(dir: &Path) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            empty(&path);
        } else {
            let _ = fs::remove_file(path);
        }
    }
    let _ = fs::remove_dir(dir);
}

const ASIDE: &str = ".flyleaf-";

/// Next to the real folder, so moving things there is only a rename.
fn aside(beside: &Path, what: &str) -> PathBuf {
    beside.join(format!("{ASIDE}{what}-{}", std::process::id()))
}

fn names_in(dir: &Path) -> io::Result<BTreeSet<String>> {
    fs::read_dir(dir)?.map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned())).collect()
}

/// What the version that's there now says it put there. Only plain names count.
fn listed(dir: &Path) -> BTreeSet<String> {
    let list = fs::read_to_string(dir.join(LIST)).unwrap_or_default();
    let plain = |name: &&str| Path::new(name).file_name().is_some_and(|only| only == *name);
    list.lines().filter(plain).map(String::from).collect()
}

/// Rename, giving a virus scanner a moment to finish with a file it has only just seen.
fn shift(from: &Path, to: &Path) -> io::Result<()> {
    /// Access denied, sharing violation, lock violation.
    const BUSY: [i32; 3] = [5, 32, 33];
    let mut tries = 0;
    loop {
        match fs::rename(from, to) {
            Err(e) if tries < 20 && e.raw_os_error().is_some_and(|code| BUSY.contains(&code)) => tries += 1,
            done => return done,
        }
        sleep(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup::payload::tests::setup;
    use std::{fs::OpenOptions, os::windows::fs::OpenOptionsExt};

    struct Scratch(PathBuf);
    impl Scratch {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("flyleaf-files-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).unwrap();
            Self(root)
        }
        fn dir(&self) -> PathBuf {
            self.0.join("Programs/flyleaf")
        }
        fn read(&self, name: &str) -> Option<String> {
            fs::read_to_string(self.dir().join(name)).ok()
        }
        fn install(&self, program: &str, files: &[(&str, &str)]) -> Result<u64> {
            put(&setup(&self.0.join("setup.exe"), program, files), &self.dir(), |_, _| {})
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn updates_and_leaves_no_trace() {
        let s = Scratch::new("whole");
        assert_eq!(s.install("one", &[("a.dll", "one"), ("plugins/x/x.json", "one"), ("gone.txt", "one")]).unwrap(), 12);
        fs::write(s.dir().join("mine.txt"), "mine").unwrap();
        s.install("two", &[("a.dll", "two"), ("plugins/x/x.json", "two")]).unwrap();
        assert_eq!(s.read("flyleaf.exe").unwrap(), "two");
        assert_eq!(s.read("plugins/x/x.json").unwrap(), "two");
        // What the new version doesn't have goes. What we didn't put there stays.
        assert_eq!(s.read("gone.txt"), None);
        assert_eq!(s.read("mine.txt").unwrap(), "mine");

        assert_eq!(take_away(&s.dir(), |_, _| {}).unwrap(), None);
        assert_eq!(names_in(&s.dir()).unwrap().into_iter().collect::<Vec<_>>(), ["mine.txt"]);
        assert_eq!(names_in(&s.0.join("Programs")).unwrap().into_iter().collect::<Vec<_>>(), ["flyleaf"]);
    }

    #[test]
    fn waits_for_a_scanner_to_finish() {
        let s = Scratch::new("scanner");
        s.install("one", &[("a.dll", "one")]).unwrap();
        let held = OpenOptions::new().read(true).share_mode(0).open(s.dir().join("a.dll")).unwrap();
        let scanner = std::thread::spawn(move || {
            sleep(Duration::from_millis(400));
            drop(held);
        });
        s.install("two", &[("a.dll", "two")]).unwrap();
        scanner.join().unwrap();
        assert_eq!(s.read("a.dll").unwrap(), "two");
    }

    #[test]
    fn a_stuck_file_undoes_the_lot() {
        let s = Scratch::new("stuck");
        s.install("one", &[("a.dll", "one"), ("z.dll", "one")]).unwrap();
        // Nobody else may touch it, the way a scanner or a backup holds a file.
        let held = OpenOptions::new().read(true).share_mode(0).open(s.dir().join("z.dll")).unwrap();
        assert!(s.install("two", &[("a.dll", "two"), ("z.dll", "two")]).is_err());
        drop(held);
        for name in ["flyleaf.exe", "a.dll", "z.dll"] {
            assert_eq!(s.read(name).unwrap(), "one", "{name}");
        }
    }
}
