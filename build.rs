//! The command line has so many commands that clap's builder code, in a debug build, needs more than Windows' default
//! 1 MB of stack for the main thread (the program overflowed on `--version`). Asking the linker for 8 MB here works
//! whichever folder cargo runs from (a `.cargo/config.toml` is read only from the folder it runs in). A macOS main
//! thread already has 8 MB.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if os == "windows" && env == "msvc" {
        println!("cargo:rustc-link-arg-bins=/STACK:8388608");
    }
}
