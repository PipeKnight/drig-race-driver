fn main() {
    #[cfg(target_os = "macos")]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=src/spatial.m");
        cc::Build::new()
            .file("src/spatial.m")
            .flag("-fobjc-arc")
            .compile("drig_spatial");
        // The player can also start on systems predating macOS 13.
        println!("cargo:rustc-link-arg=-Wl,-weak_framework,MetalFX");
    }
}
