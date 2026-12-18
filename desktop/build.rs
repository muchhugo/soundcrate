//! On Windows, puts the app icon into the .exe as icon resource 1. GPUI loads
//! that same resource for the window and the taskbar.

fn main() {
    println!("cargo:rerun-if-changed=windows/soundcrate.rc");
    println!("cargo:rerun-if-changed=../assets/icons/soundcrate.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let icons = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/icons");
    embed_resource::compile(
        "windows/soundcrate.rc",
        embed_resource::ParamsIncludeDirs([icons]),
    )
    .manifest_optional()
    .unwrap();
}
