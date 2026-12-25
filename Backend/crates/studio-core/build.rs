//! Compiles the window helper (src/screens_helper.rs) into Taricha. It is a
//! Windows program also when Taricha is built in WSL, which takes Rust's
//! Windows target there: see To build in AGENTS.md. Without it everything else
//! works, and only apps shown inside don't.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    const SOURCE: &str = "src/screens_helper.rs";
    println!("cargo:rerun-if-changed={SOURCE}");
    println!("cargo:rerun-if-changed=src/recycle_bin.rs");
    println!("cargo:rerun-if-changed=build.rs");
    let var = |name| std::env::var(name).unwrap_or_default();
    let exe = PathBuf::from(var("OUT_DIR")).join("window-helper.exe");
    let own = var("TARGET");
    let linkers: &[&[&str]] = match var("CARGO_CFG_TARGET_OS").as_str() {
        "windows" => &[&[]],
        // Rust's own linker, or else the one of the mingw-w64 package.
        "linux" => &[&["-Clinker=rust-lld", "-Clinker-flavor=ld.lld", "-Clink-self-contained=yes"], &[]],
        _ => &[],
    };
    let target = if own.contains("windows") { own.as_str() } else { "x86_64-pc-windows-gnu" };
    let built = linkers.iter().any(|linker| {
        let run = Command::new(var("RUSTC"))
            .args(["--edition=2024", "--crate-name=window_helper", "-Copt-level=3", "-Cstrip=symbols", "--target", target])
            .args(*linker)
            .arg("-o")
            .arg(&exe)
            .arg(SOURCE)
            .output();
        run.is_ok_and(|r| r.status.success())
    });
    if !built {
        std::fs::write(&exe, []).expect("the build folder can be written to");
        if !linkers.is_empty() {
            println!("cargo:warning=The window helper was not built: apps can't be shown inside Taricha. See To build in AGENTS.md.");
        }
    }
}
