//! Gives the Windows programs their icon and version details, so Explorer,
//! the taskbar and Add or Remove Programs show GemCraft's gem. Needs rc.exe
//! from the Windows SDK; without it the programs build unchanged.
use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon/gemcraft.ico");
    println!("cargo:rerun-if-changed=src/app.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc")
    {
        return;
    }
    let Some(rc) = find_rc() else {
        println!("cargo:warning=rc.exe not found; building without an embedded icon");
        return;
    };
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let build = fs::read_to_string(root.join("src/app.rs"))
        .ok()
        .and_then(|s| {
            let start = s.find("pub const BUILD: &str = \"")? + 25;
            Some(s[start..start + s[start..].find('"')?].to_owned())
        })
        .unwrap_or_else(|| env::var("CARGO_PKG_VERSION").unwrap());
    let numbers: Vec<u16> = build
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|n| n.parse().ok())
        .chain([0; 4])
        .take(3)
        .collect();
    let version = format!("{},{},{},0", numbers[0], numbers[1], numbers[2]);
    let icon = root.join("assets/icon/gemcraft.ico");
    let script = format!(
        r#"#include <winver.h>
1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {version}
PRODUCTVERSION {version}
FILEOS VOS_NT_WINDOWS32
FILETYPE VFT_APP
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "GemCraft"
      VALUE "FileDescription", "GemCraft gemstone faceting workspace"
      VALUE "FileVersion", "{build}"
      VALUE "ProductName", "GemCraft"
      VALUE "ProductVersion", "{build}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        icon = icon.display().to_string().replace('\\', "\\\\"),
    );
    let rc_file = out.join("gemcraft.rc");
    let res_file = out.join("gemcraft.res");
    fs::write(&rc_file, script).unwrap();
    let mut command = Command::new(&rc);
    command.arg("/nologo").arg("/fo").arg(&res_file);
    // winver.h lives in the SDK's um and shared include folders.
    if let Some(include) = sdk_include(&rc) {
        for sub in ["um", "shared"] {
            command.arg("/I").arg(include.join(sub));
        }
    }
    let status = command.arg(&rc_file).status();
    if status.is_ok_and(|s| s.success()) {
        println!("cargo:rustc-link-arg-bins={}", res_file.display());
    } else {
        println!("cargo:warning=rc.exe failed; building without an embedded icon");
    }
}

fn find_rc() -> Option<PathBuf> {
    let kits = PathBuf::from(
        env::var_os("ProgramFiles(x86)").unwrap_or_else(|| r"C:\Program Files (x86)".into()),
    )
    .join(r"Windows Kits\10\bin");
    let mut versions: Vec<PathBuf> = fs::read_dir(&kits)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.join(r"x64\rc.exe").is_file())
        .collect();
    versions.sort();
    versions.pop().map(|p| p.join(r"x64\rc.exe"))
}

fn sdk_include(rc: &std::path::Path) -> Option<PathBuf> {
    // ...\Windows Kits\10\bin\<version>\x64\rc.exe -> ...\Windows Kits\10\Include\<version>
    let version_dir = rc.parent()?.parent()?;
    let kits = version_dir.parent()?.parent()?;
    let include = kits.join("Include").join(version_dir.file_name()?);
    include.is_dir().then_some(include)
}
