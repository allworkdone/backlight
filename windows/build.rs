fn main() {
    // One version for both apps.
    let plist = "../app/Resources/Info.plist";
    println!("cargo:rerun-if-changed={plist}");
    let text = std::fs::read_to_string(plist).expect("Info.plist");
    let after = text.split("<key>CFBundleShortVersionString</key><string>").nth(1).expect("version");
    let version = after.split('<').next().unwrap();
    println!("cargo:rustc-env=BACKLIGHT_VERSION={version}");

    // The same look on every system, so pictures made elsewhere show what Windows shows.
    let style = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    slint_build::compile_with_config("ui/app.slint", style).expect("interface");

    #[cfg(windows)]
    {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("ui/icon.ico").set("ProductName", "Backlight").set("FileDescription", "Backlight");
        r.set("FileVersion", version).set("ProductVersion", version);
        r.set("LegalCopyright", "allworkdone");
        r.compile().expect("resources");
    }
}
