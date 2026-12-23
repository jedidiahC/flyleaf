/// Puts the icon inside flyleaf.exe. GPUI uses resource 1 for the window and taskbar.
fn main() {
    println!("cargo:rerun-if-changed=assets/icon/flyleaf.ico");
    embed_resource::compile_for("assets/icon/flyleaf.rc", ["flyleaf"], embed_resource::NONE)
        .manifest_required()
        .unwrap();
}
