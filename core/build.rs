//! On macOS, the prebuilt ONNX Runtime that `ort` downloads calls
//! `__isPlatformVersionAtLeast` (from `@available` checks). That function lives
//! in clang's runtime library, which rustc doesn't link on its own, so the
//! release binary fails to link without this.

use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "macos" || std::env::var_os("CARGO_FEATURE_ORT_DOWNLOAD").is_none() {
        return;
    }
    let Ok(out) = Command::new("xcrun")
        .args(["clang", "--print-runtime-dir"])
        .output()
    else {
        println!("cargo:warning=xcrun not found; linking ONNX Runtime may fail");
        return;
    };
    let dir = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if !out.status.success() || dir.is_empty() {
        println!("cargo:warning=clang runtime dir not found; linking ONNX Runtime may fail");
        return;
    }
    println!("cargo:rustc-link-search=native={dir}");
    println!("cargo:rustc-link-lib=static=clang_rt.osx");
}
