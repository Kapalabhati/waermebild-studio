// Embeds the Windows version information (product name, version) into the .exe.
// SignPath checks these fields before signing.

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set("ProductName", "Waermebild-Studio")
            .set("FileDescription", "Waermebild-Studio")
            .set("CompanyName", "kapalabathi")
            .set("LegalCopyright", "Copyright (c) 2026 kapalabathi, MIT License")
            .set("OriginalFilename", "waermebild-studio.exe");
        // GNU toolchain: windres does not quote its include path, so a project folder with a
        // space in its name breaks the build. No include files are used, "." is enough.
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
            std::env::set_var("CARGO_MANIFEST_DIR", ".");
        }
        res.compile().expect("Windows-Ressourcen konnten nicht eingebettet werden");
    }
}
