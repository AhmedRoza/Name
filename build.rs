fn main() {
    // Embeds the app icon into the Windows exe (resource object made with `zig rc`).
    if std::env::var("CARGO_CFG_TARGET_OS").map(|t| t == "windows").unwrap_or(false) {
        let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        println!("cargo:rustc-link-arg={}/assets/nem_icon.obj", dir);
        println!("cargo:rerun-if-changed=assets/nem_icon.obj");
    }
}
