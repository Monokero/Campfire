fn main() {
    #[cfg(windows)]
    {
        const ICON: &str = "../../src-tauri/icons/icon.ico";
        println!("cargo:rerun-if-changed={ICON}");
        tauri_winres::WindowsResource::new()
            // The tray menu links TaskDialogIndirect. The Tauri UI's manifest
            // only covers campfire.exe, so the daemon needs its own dependency.
            .set_manifest(include_str!("app.manifest"))
            .set_icon(ICON)
            .set("ProductName", "Campfire")
            .set("FileDescription", "Campfire")
            .compile()
            .expect("embed the Campfire notification icon");
    }
}
