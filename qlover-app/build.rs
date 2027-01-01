//! Lets debug builds find their dynamic libraries when they run without cargo, and gives the
//! program its icon on Windows.

use std::{env, process::Command};

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    add_resources();
    let is_set = |name| env::var_os(name).is_some();
    if !is_set("CARGO_FEATURE_DYNAMIC")
        || !is_set("CARGO_CFG_DEBUG_ASSERTIONS")
        || !is_set("CARGO_CFG_UNIX")
    {
        return;
    }
    let origin = match env::var("CARGO_CFG_TARGET_VENDOR").as_deref() {
        Ok("apple") => "@loader_path",
        _ => "$ORIGIN",
    };
    println!("cargo::rustc-link-arg-bins=-Wl,-rpath,{origin}");

    // The standard library is dynamic too.
    let output = Command::new(env::var_os("RUSTC").expect("cargo sets RUSTC"))
        .args(["--print", "target-libdir", "--target"])
        .arg(env::var_os("TARGET").expect("cargo sets TARGET"))
        .output()
        .expect("rustc runs");
    let std = String::from_utf8(output.stdout).expect("the path is UTF-8");
    println!("cargo::rustc-link-arg-bins=-Wl,-rpath,{}", std.trim());
}

/// Adds the icon and the manifest to the program, which only the tools of Windows can.
fn add_resources() {
    #[cfg(windows)]
    {
        println!("cargo::rerun-if-changed=windows");
        winresource::WindowsResource::new()
            .set_icon("windows/qlover.ico")
            .set_manifest_file("windows/qlover.manifest")
            .compile()
            .expect("the resource compiler of the Windows SDK runs");
    }
}
