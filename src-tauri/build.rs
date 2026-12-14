fn main() {
    // Android devices with 16 KB memory pages need the native library aligned to match;
    // NDK r27 still defaults to 4 KB.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        println!("cargo:rustc-link-arg=-Wl,-z,max-page-size=16384");
    }
    tauri_build::build()
}
