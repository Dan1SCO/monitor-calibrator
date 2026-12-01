//! Windows only: an 8 MB main stack (clap's builder code in a debug build overflows the default 1 MB, and a
//! `.cargo/config.toml` is read only from the folder cargo starts in), and the exe's icon, version info and manifest
//! (per-monitor DPI v2, so Windows never bitmap-stretches the window at 125 or 150 %).
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/app.manifest");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if os == "windows" && env == "msvc" {
        println!("cargo:rustc-link-arg-bins=/STACK:8388608");
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico")
            .set_manifest_file("assets/app.manifest")
            .set("FileDescription", "Monitor Calibrator")
            .set("ProductName", "Monitor Calibrator");
        if let Err(e) = res.compile() {
            panic!(
                "cannot embed the icon, version and manifest (needs rc.exe from the Windows SDK): {e}"
            );
        }
    }
}
