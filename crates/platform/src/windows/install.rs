//! What Windows is told about an installed flyleaf: that it opens PDFs and EPUBs, where it is in Start, and
//! how to take it off again. All of it is this user's alone, so nothing here needs an administrator.
use crate::Reader;
use std::path::{Path, PathBuf};
use windows::{
    Win32::{
        System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IPersistFile},
        UI::Shell::{
            ASSOCF_INIT_IGNOREUNKNOWN, ASSOCSTR, ASSOCSTR_FRIENDLYAPPNAME, ASSOCSTR_PROGID, AssocQueryStringW, IShellLinkW,
            SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify, ShellExecuteW, ShellLink,
        },
        UI::WindowsAndMessaging::SW_SHOWNORMAL,
    },
    core::{HSTRING, Interface, PCWSTR, PWSTR, Result, w},
};
use windows_registry::CURRENT_USER;

const EXE: &str = "flyleaf.exe";
const ABOUT: &str = "A quiet place to read PDFs and EPUBs";

struct Kind {
    /// With its dot.
    ending: &'static str,
    /// Windows' name for "a PDF, the way flyleaf opens it".
    id: &'static str,
    /// What Explorer calls one, and more than one.
    one: &'static str,
    many: &'static str,
    /// Its icon in flyleaf.exe, from assets/icon/flyleaf.rc.
    icon: u32,
}
const KINDS: [Kind; 2] = [
    Kind { ending: ".pdf", id: "flyleaf.pdf", one: "PDF document", many: "PDFs", icon: 2 },
    Kind { ending: ".epub", id: "flyleaf.epub", one: "EPUB book", many: "EPUBs", icon: 3 },
];

/// Where flyleaf goes, and where it's written down.
pub struct Install {
    /// The folder with the programs in it.
    pub dir: PathBuf,
    start_menu: PathBuf,
    /// In front of every registry path. Only a test copy has one.
    keys: String,
}

impl Install {
    /// `FLYLEAF_SETUP` points a test copy at a folder of its own, away from the real Start menu and registry.
    pub fn here() -> Option<Self> {
        if let Some(root) = std::env::var_os("FLYLEAF_SETUP").map(PathBuf::from) {
            return Some(Self::test_copy(&root));
        }
        Some(Self {
            dir: super::app_data()?.join("Programs\\flyleaf"),
            start_menu: super::roaming("Microsoft\\Windows\\Start Menu\\Programs")?,
            keys: String::new(),
        })
    }

    fn test_copy(root: &Path) -> Self {
        let name = root.file_name().unwrap_or_default().to_string_lossy();
        Self { dir: root.join("Programs\\flyleaf"), start_menu: root.join("Start"), keys: format!("Software\\flyleaf-test\\{name}\\") }
    }

    pub fn exe(&self) -> PathBuf {
        self.dir.join(EXE)
    }

    /// The version that's installed now.
    pub fn version(&self) -> Option<String> {
        CURRENT_USER.open(self.uninstall_key()).ok()?.get_string("DisplayVersion").ok()
    }

    fn uninstall_key(&self) -> String {
        format!("{}Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\flyleaf", self.keys)
    }

    fn shortcut(&self) -> PathBuf {
        self.start_menu.join("flyleaf.lnk")
    }

    /// Tell Windows about it. Saying it again after an update is fine.
    pub fn register(&self, version: &str, bytes: u64) -> Result<()> {
        let exe = self.exe().display().to_string();
        let open = format!("\"{exe}\" \"%1\"");
        let set = |path: &str, name: &str, value: &str| -> Result<()> {
            CURRENT_USER.create(format!("{}{path}", self.keys))?.set_string(name, value)
        };
        let app = format!("Software\\Classes\\Applications\\{EXE}");
        let able = "Software\\flyleaf\\Capabilities";
        set(&app, "FriendlyAppName", "flyleaf")?;
        set(&format!("{app}\\DefaultIcon"), "", &format!("{exe},0"))?;
        set(&format!("{app}\\shell\\open\\command"), "", &open)?;
        set(able, "ApplicationName", "flyleaf")?;
        set(able, "ApplicationDescription", ABOUT)?;
        set(able, "ApplicationIcon", &format!("{exe},0"))?;
        for kind in &KINDS {
            let class = format!("Software\\Classes\\{}", kind.id);
            set(&class, "", kind.one)?;
            set(&class, "FriendlyTypeName", kind.one)?;
            set(&format!("{class}\\DefaultIcon"), "", &format!("{exe},-{}", kind.icon))?;
            set(&format!("{class}\\shell\\open"), "FriendlyAppName", "flyleaf")?;
            set(&format!("{class}\\shell\\open\\command"), "", &open)?;
            // Among the ways to open one. Which of them is the default is never ours to say.
            set(&format!("Software\\Classes\\{}\\OpenWithProgids", kind.ending), kind.id, "")?;
            set(&format!("{app}\\SupportedTypes"), kind.ending, "")?;
            set(&format!("{able}\\FileAssociations"), kind.ending, kind.id)?;
        }
        set("Software\\RegisteredApplications", "flyleaf", able)?;
        set(&format!("Software\\Microsoft\\Windows\\CurrentVersion\\App Paths\\{EXE}"), "", &exe)?;

        // The row in Settings, Installed apps.
        let row = CURRENT_USER.create(self.uninstall_key())?;
        row.set_string("DisplayName", "flyleaf")?;
        row.set_string("DisplayVersion", version)?;
        row.set_string("DisplayIcon", format!("{exe},0"))?;
        row.set_string("Publisher", "Jedidiah Cheng")?;
        row.set_string("URLInfoAbout", "https://github.com/jedidiahC/flyleaf")?;
        row.set_string("InstallLocation", self.dir.display().to_string())?;
        row.set_string("UninstallString", format!("\"{exe}\" --uninstall"))?;
        row.set_string("QuietUninstallString", format!("\"{exe}\" --uninstall --quiet"))?;
        row.set_u32("EstimatedSize", u32::try_from(bytes / 1024).unwrap_or(u32::MAX))?;
        row.set_u32("NoModify", 1)?;
        row.set_u32("NoRepair", 1)?;

        self.add_to_start()?;
        tell_explorer();
        Ok(())
    }

    /// Take back everything `register` said. Anything that's already gone is fine.
    pub fn unregister(&self) {
        let _ = std::fs::remove_file(self.shortcut());
        let tree = |path: &str| {
            let _ = CURRENT_USER.remove_tree(format!("{}{path}", self.keys));
        };
        let value = |path: &str, name: &str| {
            if let Ok(key) = CURRENT_USER.options().read().write().open(format!("{}{path}", self.keys)) {
                let _ = key.remove_value(name);
            }
        };
        value("Software\\RegisteredApplications", "flyleaf");
        for kind in &KINDS {
            value(&format!("Software\\Classes\\{}\\OpenWithProgids", kind.ending), kind.id);
            tree(&format!("Software\\Classes\\{}", kind.id));
        }
        tree(&format!("Software\\Classes\\Applications\\{EXE}"));
        tree("Software\\flyleaf");
        tree(&format!("Software\\Microsoft\\Windows\\CurrentVersion\\App Paths\\{EXE}"));
        tree("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\flyleaf");
        if !self.keys.is_empty() {
            let _ = CURRENT_USER.remove_tree(self.keys.trim_end_matches('\\'));
        }
        tell_explorer();
    }

    fn add_to_start(&self) -> Result<()> {
        std::fs::create_dir_all(&self.start_menu)?;
        unsafe {
            // It may be set up on this thread already, which is all we need.
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(self.exe().as_path()))?;
            link.SetWorkingDirectory(&HSTRING::from(self.dir.as_path()))?;
            link.SetDescription(&HSTRING::from(ABOUT))?;
            link.cast::<IPersistFile>()?.Save(&HSTRING::from(self.shortcut().as_path()), true)
        }
    }
}

/// Have Explorer look at its icons and "Open with" lists again.
fn tell_explorer() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) }
}

/// Which app opens each kind of book, if this flyleaf is the installed one. A copy that was only unzipped
/// isn't on Windows' list, so there'd be nothing to choose.
pub fn readers() -> Option<Vec<Reader>> {
    let install = Install::here()?;
    let known = CURRENT_USER.open(format!("{}Software\\flyleaf\\Capabilities", install.keys)).is_ok();
    (known && std::env::current_exe().ok()? == install.exe()).then(who_opens)
}

pub fn who_opens() -> Vec<Reader> {
    let one = |kind: &Kind| Reader {
        kind: kind.many,
        app: ask(kind.ending, ASSOCSTR_FRIENDLYAPPNAME),
        ours: ask(kind.ending, ASSOCSTR_PROGID).is_some_and(|id| id == kind.id),
    };
    KINDS.iter().map(one).collect()
}

fn ask(ending: &str, what: ASSOCSTR) -> Option<String> {
    let mut answer = [0u16; 512];
    let mut len = answer.len() as u32;
    let ending = HSTRING::from(ending);
    // Otherwise a kind that nothing opens is said to open in "Pick an app".
    unsafe { AssocQueryStringW(ASSOCF_INIT_IGNOREUNKNOWN, what, &ending, PCWSTR::null(), Some(PWSTR(answer.as_mut_ptr())), &mut len) }
        .ok()
        .ok()?;
    // The length takes in the zero at the end.
    let answer = String::from_utf16_lossy(answer.get(..(len as usize).checked_sub(1)?)?);
    (!answer.is_empty()).then_some(answer)
}

/// Flyleaf's own page in Settings, Default apps. Windows doesn't let an app make the choice itself.
pub fn choose_reader() {
    // Not by way of explorer.exe, which takes a link with a question mark in it for a folder and opens Documents.
    let page = w!("ms-settings:defaultapps?registeredAppUser=flyleaf");
    let opened = unsafe { ShellExecuteW(None, w!("open"), page, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    // It answers with a number, and anything up to 32 is an error.
    if opened.0 as usize <= 32 {
        eprintln!("opening Settings: error {}", opened.0 as usize);
    }
}

/// Delete a folder once the program in it, this one, has stopped. A program can't delete itself.
pub fn delete_later(dir: &Path) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    let mut wait = std::process::Command::new("cmd.exe");
    super::hide_console(&mut wait);
    // The path goes by way of a variable, so nothing in it can be taken for a command.
    wait.env("FLYLEAF_LEFT", dir)
        .current_dir(std::env::temp_dir())
        .raw_arg(r#"/d /c for /l %i in (1,1,60) do @if exist "%FLYLEAF_LEFT%" (ping -n 2 127.0.0.1 >nul & rd /s /q "%FLYLEAF_LEFT%")"#)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_nothing_behind() {
        let root = std::env::temp_dir().join(format!("flyleaf-install-{}", std::process::id()));
        let install = Install::test_copy(&root);
        assert_eq!(install.version(), None);
        install.register("1.2.3", 5 << 20).unwrap();
        install.register("1.2.4", 5 << 20).unwrap();
        assert_eq!(install.version().as_deref(), Some("1.2.4"));
        assert!(install.shortcut().is_file());
        let command = CURRENT_USER.open(format!("{}Software\\Classes\\flyleaf.pdf\\shell\\open\\command", install.keys));
        assert_eq!(command.unwrap().get_string("").unwrap(), format!("\"{}\" \"%1\"", install.exe().display()));
        install.unregister();
        assert_eq!(install.version(), None);
        assert!(!install.shortcut().exists());
        assert!(CURRENT_USER.open(install.keys.trim_end_matches('\\')).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}
