//! Single source of the display name, and the Windows version resource.
//!
//! Browsers on Windows show the exe's FileDescription in their "Open …?"
//! prompt; without a version resource they fall back to the file name.

use std::{env, fs, path::PathBuf};

const APP_NAME: &str = "Solved Exile build opener (unofficial)";

fn main() {
    println!("cargo:rustc-env=POB_SE_APP_NAME={APP_NAME}");
    println!("cargo:rerun-if-changed=build.rs");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let mut parts: Vec<u16> = version
        .split(['.', '-'])
        .take(3)
        .map(|p| p.parse().unwrap_or(0))
        .collect();
    parts.resize(4, 0);
    let numeric = parts
        .iter()
        .map(u16::to_string)
        .collect::<Vec<_>>()
        .join(",");

    let rc = format!(
        r#"#include <winver.h>
1 VERSIONINFO
FILEVERSION {numeric}
PRODUCTVERSION {numeric}
FILEOS VOS_NT_WINDOWS32
FILETYPE VFT_APP
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "pob-se contributors"
      VALUE "FileDescription", "{APP_NAME}"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "pob-se"
      VALUE "LegalCopyright", "MIT License"
      VALUE "OriginalFilename", "pob-se.exe"
      VALUE "ProductName", "{APP_NAME}"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    let path = PathBuf::from(env::var("OUT_DIR").unwrap()).join("pob-se.rc");
    fs::write(&path, rc).unwrap();
    embed_resource::compile(&path, embed_resource::NONE)
        .manifest_optional()
        .unwrap();
}
