//! `cargo xtask package` builds flyleaf for release and packs it for the system it's run on: a zip and
//! an installer on Windows, a disk image on a Mac. It ends up in target/dist. The release workflow runs the same thing.
//!
//! `cargo xtask smoke` starts what `package` made and reads a book with it, by way of its MCP server.
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod os;
#[cfg(windows)]
#[path = "windows.rs"]
mod os;
mod smoke;

use anyhow::{Context as _, Result, bail, ensure};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

/// Everything that goes in the package and has to be built.
const PROGRAMS: [&str; 3] = ["flyleaf", "flyleaf-mcp", "flyleaf-obsidian"];

fn main() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().context("xtask isn't in a checkout")?;
    env::set_current_dir(root)?;
    match env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [task] if task == "package" => package(),
        [task] if task == "smoke" => smoke::run(),
        _ => bail!("usage: cargo xtask package | smoke"),
    }
}

fn package() -> Result<()> {
    let version = version()?;
    let mut build = cargo();
    build.args(["build", "--release", "--locked", "--package", "flyleaf", "--target", os::TARGET]);
    run(build.envs(os::BUILD_WITH))?;
    let built = PathBuf::from(env::var_os("CARGO_TARGET_DIR").unwrap_or("target".into())).join(os::TARGET).join("release");

    let stage = stage(&version);
    if stage.exists() {
        fs::remove_dir_all(&stage)?;
    }
    fs::create_dir_all(&stage)?;
    for package in os::pack(&built, &stage)? {
        println!("{}", package.display());
    }
    Ok(())
}

/// The folder a package is laid out in before it's packed.
fn stage(version: &str) -> PathBuf {
    Path::new("target/dist").join(format!("flyleaf-{version}-{}", os::NAME))
}

fn cargo() -> Command {
    Command::new(env::var_os("CARGO").unwrap_or("cargo".into()))
}

/// From Cargo.toml, so there's one place to change it. A tag that says otherwise is a mistake.
fn version() -> Result<String> {
    let id = cargo().args(["pkgid", "--package", "flyleaf"]).output()?;
    ensure!(id.status.success(), "cargo pkgid failed");
    let id = String::from_utf8(id.stdout)?;
    let version = id.trim().rsplit(['@', '#']).next().context("no version")?.to_string();
    if env::var("GITHUB_REF_TYPE").is_ok_and(|kind| kind == "tag") {
        let tag = env::var("GITHUB_REF_NAME")?;
        ensure!(tag == format!("v{version}"), "the tag is {tag}, but Cargo.toml says {version}");
    }
    Ok(version)
}

fn run(command: &mut Command) -> Result<()> {
    let status = command.status().with_context(|| format!("starting {command:?}"))?;
    ensure!(status.success(), "{command:?} failed");
    Ok(())
}

fn copy(from: impl AsRef<Path>, to: impl AsRef<Path>) -> Result<()> {
    let (from, to) = (from.as_ref(), to.as_ref());
    if from.is_dir() {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            copy(entry.path(), to.join(entry.file_name()))?;
        }
        return Ok(());
    }
    fs::create_dir_all(to.parent().context("nowhere to copy to")?)?;
    fs::copy(from, to).with_context(|| format!("copying {} to {}", from.display(), to.display()))?;
    Ok(())
}

/// What the parts flyleaf is built with ask to have kept beside them.
fn copy_licences(to: &Path) -> Result<()> {
    copy("LICENSE", to.join("LICENSE"))?;
    let theirs = to.join("licenses");
    copy("vendor/pdfium/licenses", theirs.join("pdfium"))?;
    copy("vendor/pdfium/LICENSE", theirs.join("pdfium/LICENSE"))?;
    copy("assets/fonts/literata-OFL.txt", theirs.join("literata-OFL.txt"))?;
    copy("assets/fonts/schibstedgrotesk-OFL.txt", theirs.join("schibstedgrotesk-OFL.txt"))?;
    copy("assets/fonts/icons/LICENSE", theirs.join("fluent-icons-MIT.txt"))
}
