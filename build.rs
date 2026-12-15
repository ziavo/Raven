//! Embeds the app icon (resource 1, which GPUI and the tray load) and version info in raven.exe.
//! GPUI embeds its own manifest, so this resource file has none.

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") { return; }
    println!("cargo:rerun-if-changed=icons/icon.ico");
    let v = std::env::var("CARGO_PKG_VERSION").unwrap();
    let n: Vec<&str> = v.split(['.', '-']).take(3).collect();
    let num = format!("{},{},{},0", n[0], n[1], n[2]);
    let icon = format!("{}/icons/icon.ico", std::env::var("CARGO_MANIFEST_DIR").unwrap()).replace('\\', "/");
    let rc = format!(
        r#"1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {num}
PRODUCTVERSION {num}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "ziavo"
      VALUE "FileDescription", "Raven"
      VALUE "FileVersion", "{v}"
      VALUE "InternalName", "raven"
      VALUE "OriginalFilename", "raven.exe"
      VALUE "ProductName", "Raven"
      VALUE "ProductVersion", "{v}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    let path = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("raven.rc");
    std::fs::write(&path, rc).unwrap();
    embed_resource::compile(&path, embed_resource::NONE).manifest_optional().unwrap();
}
