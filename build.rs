use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets/meowsic.ico");
    println!("cargo:rerun-if-changed=assets/meowsic.rc");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let object = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("meowsic.o");
    let status = Command::new("windres")
        .args(["-i", "assets/meowsic.rc", "-O", "coff", "-o"])
        .arg(&object)
        .status()
        .expect("Install MinGW-w64 windres on PATH to embed the Meowsic icon");
    assert!(status.success(), "windres failed to build the Meowsic icon");
    println!("cargo:rustc-link-arg-bin=meowsic={}", object.display());
}
