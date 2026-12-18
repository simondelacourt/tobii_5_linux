use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=../packaging/icons.gresource.xml");
    println!("cargo:rerun-if-changed=../packaging/io.github.simondelacourt.Headway.svg");
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("headway.gresource");
    let status = Command::new("glib-compile-resources")
        .current_dir("../packaging")
        .args(["icons.gresource.xml", "--target"])
        .arg(output)
        .status()
        .expect("install GLib development tools for glib-compile-resources");
    assert!(status.success(), "failed to embed the Headway icon");
}
