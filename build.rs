use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rustc-link-lib=user32");
    println!("cargo:rustc-link-lib=comdlg32");
    println!("cargo:rustc-link-lib=shell32");
    println!("cargo:rerun-if-changed=assets/app.ico");

    // shortcut: icon embedded with windres; hosts without it (MSVC) build
    // iconless with a warning. Upgrade path: winres crate.
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let rc = out.join("app.rc");
    let ico = root.join("assets").join("app.ico");
    let ico_path = ico.display().to_string().replace('\\', "/");
    if fs::write(&rc, format!("1 ICON \"{ico_path}\"\n")).is_err() {
        return;
    }
    let obj = out.join("icon.o");
    let built = Command::new("windres")
        .args(["-O", "coff", "-o"])
        .arg(&obj)
        .arg(&rc)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if built {
        println!("cargo:rustc-link-arg={}", obj.display());
    } else {
        eprintln!("warning: windres not found or failed; building without app icon");
    }
}
