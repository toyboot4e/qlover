//! Lets debug builds find their dynamic libraries when they run without cargo.

use std::{env, process::Command};

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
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
