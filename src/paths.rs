//! Where GemCraft keeps its settings and writes its outputs.
//!
//! The portable zip ships a `portable-data` folder beside the program; while
//! it exists, settings stay there and outputs go beside the program, so the
//! whole folder can move between computers. An installed copy has no such
//! folder (its program folder is read-only), so it uses the user's own
//! folders: settings in the per-user application data folder, outputs in
//! Documents\GemCraft.
use std::path::{Path, PathBuf};

/// The folder holding the GemCraft program.
pub fn program_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.canonicalize().ok().or(Some(exe)))
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
}

fn portable_folder() -> Option<PathBuf> {
    program_dir()
        .map(|dir| dir.join("portable-data"))
        .filter(|dir| dir.is_dir())
}

/// True for the portable zip: everything stays beside the program.
pub fn is_portable() -> bool {
    portable_folder().is_some()
}

/// Settings, saved materials and lighting, and session recovery.
/// `GEMCRAFT_DATA_DIR` overrides it, for tests and managed installs.
pub fn data_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("GEMCRAFT_DATA_DIR") {
        return Some(PathBuf::from(dir));
    }
    portable_folder().or_else(|| user_data_dir().map(|dir| dir.join(APP_FOLDER)))
}

/// The default folder for exported files, images and PDFs. Relative output
/// names are placed here.
pub fn output_dir() -> Option<PathBuf> {
    if is_portable() {
        return program_dir();
    }
    let dir = documents_dir()?.join("GemCraft");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// The example designs installed with GemCraft.
pub fn examples_dir() -> PathBuf {
    let program = program_dir().unwrap_or_else(|| PathBuf::from("."));
    // A macOS app bundle keeps them in Contents/Resources.
    let bundled = program.join("../Resources/Examples");
    if !program.join("Examples").is_dir() && bundled.is_dir() {
        return bundled;
    }
    program.join("Examples")
}

#[cfg(target_os = "linux")]
const APP_FOLDER: &str = "gemcraft";
#[cfg(not(target_os = "linux"))]
const APP_FOLDER: &str = "GemCraft";

fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

fn user_data_dir() -> Option<PathBuf> {
    let absolute = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    if cfg!(windows) {
        absolute("APPDATA")
    } else if cfg!(target_os = "macos") {
        home().map(|h| h.join("Library/Application Support"))
    } else {
        absolute("XDG_DATA_HOME").or_else(|| home().map(|h| h.join(".local/share")))
    }
}

#[cfg(windows)]
fn documents_dir() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{FOLDERID_Documents, SHGetKnownFolderPath},
    };
    let mut raw = std::ptr::null_mut();
    // The Documents folder, wherever the user has moved it (OneDrive, another drive).
    let status =
        unsafe { SHGetKnownFolderPath(&FOLDERID_Documents, 0, std::ptr::null_mut(), &mut raw) };
    let path = (status == 0 && !raw.is_null()).then(|| {
        let len = (0..).take_while(|&i| unsafe { *raw.add(i) } != 0).count();
        PathBuf::from(std::ffi::OsString::from_wide(unsafe {
            std::slice::from_raw_parts(raw, len)
        }))
    });
    // The buffer is allocated by the shell even when the call fails.
    unsafe { CoTaskMemFree(raw.cast()) };
    path.or_else(|| home().map(|h| h.join("Documents")))
}

#[cfg(not(windows))]
fn documents_dir() -> Option<PathBuf> {
    let home = home()?;
    let documents = home.join("Documents");
    Some(if documents.is_dir() { documents } else { home })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folders_are_absolute_and_examples_sit_with_the_program() {
        // Tests run from target/, which has no portable-data folder.
        assert!(!is_portable());
        let program = program_dir().unwrap();
        assert!(program.is_absolute());
        assert_eq!(examples_dir(), program.join("Examples"));
        if std::env::var_os("GEMCRAFT_DATA_DIR").is_none() {
            let data = data_dir().unwrap();
            assert!(data.is_absolute() && data.ends_with(APP_FOLDER), "{data:?}");
        }
        assert!(documents_dir().unwrap().is_absolute());
    }
}
