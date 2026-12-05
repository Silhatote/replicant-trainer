//! Puts the icon, the version info and a manifest inside the Windows executable.
//!
//! The manifest asks for no elevation: the game runs as the normal user, so the trainer can
//! open it without administrator rights.

fn main() {
    println!("cargo:rerun-if-changed=assets/replicant-trainer.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        if std::path::Path::new("assets/replicant-trainer.ico").exists() {
            res.set_icon("assets/replicant-trainer.ico");
        }
        res.set("ProductName", "Replicant Trainer")
            .set("FileDescription", "Replicant Trainer")
            .set("CompanyName", "Oz Vessalius (@Silhatote)")
            .set(
                "LegalCopyright",
                "© 2026 Oz Vessalius (@Silhatote). MIT license.",
            )
            .set_manifest(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
</assembly>
"#,
            );
        if let Err(e) = res.compile() {
            println!("cargo:warning=no icon or manifest in the executable: {e}");
        }
    }
}
