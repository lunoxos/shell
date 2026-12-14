fn main() {
    println!("cargo:rustc-link-lib=dylib:+verbatim=libpolkit-agent-1.so.0");
    println!("cargo:rustc-link-lib=dylib:+verbatim=libpolkit-gobject-1.so.0");
}
