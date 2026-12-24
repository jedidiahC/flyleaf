/// Puts the icon inside flyleaf.exe. GPUI uses resource 1 for the window and taskbar;
/// the other two are for the files it opens.
/// A Mac app's icon is a file in its bundle instead, which `cargo xtask package` puts there.
#[cfg(windows)]
fn main() {
    for icon in ["flyleaf.rc", "flyleaf.ico", "pdf.ico", "epub.ico"] {
        println!("cargo:rerun-if-changed=assets/icon/{icon}");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") {
        embed_resource::compile_for("assets/icon/flyleaf.rc", ["flyleaf"], embed_resource::NONE)
            .manifest_required()
            .unwrap();
    }
}

#[cfg(not(windows))]
fn main() {}
