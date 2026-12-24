/// Puts the icon inside flyleaf.exe. GPUI uses resource 1 for the window and taskbar.
/// A Mac app's icon is a file in its bundle instead, which `cargo xtask package` puts there.
#[cfg(windows)]
fn main() {
    println!("cargo:rerun-if-changed=assets/icon/flyleaf.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") {
        embed_resource::compile_for("assets/icon/flyleaf.rc", ["flyleaf"], embed_resource::NONE)
            .manifest_required()
            .unwrap();
    }
}

#[cfg(not(windows))]
fn main() {}
