fn main() {
    // By soname, so that no -dev packages are needed.
    println!("cargo:rustc-cdylib-link-arg=-l:libpam.so.0");
    println!("cargo:rustc-cdylib-link-arg=-l:libsystemd.so.0");
    println!("cargo:rerun-if-changed=build.rs");
}
