fn main() {
    // By soname, so that no -dev packages are needed.
    println!("cargo:rustc-link-arg-bin=linux-pin-tpm-uhid=-l:libsystemd.so.0");
    println!("cargo:rerun-if-changed=build.rs");
}
