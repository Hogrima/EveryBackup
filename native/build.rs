//! Embeds the icon and version information that Explorer, shortcuts and the tray show.
use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../resources/icon.ico");
    if env::var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let part = |name: &str| env::var(format!("CARGO_PKG_VERSION_{name}")).unwrap();
    let numbers = format!("{},{},{},0", part("MAJOR"), part("MINOR"), part("PATCH"));
    // Local file names only: the resource compiler runs in OUT_DIR, whatever the path contains.
    fs::copy(root.join("../resources/icon.ico"), out.join("icon.ico")).unwrap();
    let script = format!(
        r#"#pragma code_page(65001)
1 ICON "icon.ico"
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEOS 0x40004
FILETYPE 1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "041204B0"
    BEGIN
      VALUE "FileDescription", "에브리백업"
      VALUE "ProductName", "에브리백업"
      VALUE "FileVersion", "{version}"
      VALUE "ProductVersion", "{version}"
      VALUE "OriginalFilename", "EveryBackup.exe"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0412, 0x04B0
  END
END
"#
    );
    fs::write(out.join("app.rc"), script).unwrap();
    let msvc = env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|v| v == "msvc");
    let (tool, args, file) = if msvc {
        ("rc", vec!["/nologo", "/fo", "app.res", "app.rc"], "app.res")
    } else {
        (
            "windres",
            vec!["-c", "65001", "-i", "app.rc", "-o", "app.o"],
            "app.o",
        )
    };
    let done = Command::new(tool)
        .args(args)
        .current_dir(&out)
        .status()
        .unwrap_or_else(|e| panic!("{tool} is needed to embed the app icon: {e}"));
    assert!(done.success(), "{tool} failed");
    println!("cargo:rustc-link-arg-bins={}", out.join(file).display());
}
