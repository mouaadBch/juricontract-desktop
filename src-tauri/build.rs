use std::path::Path;
use std::process::Command;

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        link_apple_runtime();
    }
    tauri_build::build()
}

/// The OCR runtime asks which macOS it runs on with `__isPlatformVersionAtLeast`. Rust has that function,
/// but loses it in release builds (`lto`, rust-lang/rust issue 164915): Apple's own library gives it back.
fn link_apple_runtime() {
    let clang = Command::new("clang")
        .arg("--print-resource-dir")
        .output()
        .expect("clang is missing: install the Xcode command line tools");
    let folder = String::from_utf8_lossy(&clang.stdout);
    let library = Path::new(folder.trim()).join("lib/darwin/libclang_rt.osx.a");
    assert!(library.is_file(), "{} is missing", library.display());
    println!("cargo:rustc-link-arg-bins={}", library.display());
}
