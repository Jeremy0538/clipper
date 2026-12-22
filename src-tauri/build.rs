fn main() {
    // Linux: libraries (WebKit) must find Clipper's drmWaitVBlank before libdrm's (webkit.rs).
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        println!("cargo:rustc-link-arg-bins=-Wl,--export-dynamic-symbol=drmWaitVBlank");
    }
    tauri_build::build()
}
