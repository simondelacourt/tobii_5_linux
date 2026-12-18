fn main() {
    // A timestamp-only rebuild must not trigger a receiver update in Games.
    println!("cargo:rustc-link-arg-cdylib=/timestamp:0");
    println!("cargo:rustc-link-arg-cdylib=/debug:none");
    println!("cargo:rustc-link-arg-cdylib=/NOENTRY");
    println!("cargo:rustc-link-arg-bins=/ENTRY:probe_main");
    println!("cargo:rustc-link-arg-bins=/SUBSYSTEM:CONSOLE");
    println!("cargo:rustc-link-arg=/NODEFAULTLIB:msvcrt.lib");
}
