fn main() {
    println!("cargo:rustc-link-arg-cdylib=/NOENTRY");
    println!("cargo:rustc-link-arg-bins=/ENTRY:probe_main");
    println!("cargo:rustc-link-arg-bins=/SUBSYSTEM:CONSOLE");
    println!("cargo:rustc-link-arg=/NODEFAULTLIB:msvcrt.lib");
}
