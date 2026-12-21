//! Versioned authoring data; meshes and session undo stacks are regenerated, not saved.
use crate::{
    file_access,
    parametric::{Authoring, Document},
};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
#[derive(Serialize, Deserialize)]
struct NativeFile {
    format: String,
    version: u32,
    units: String,
    design: Authoring,
}

pub fn encode(doc: &Document) -> Result<Vec<u8>, String> {
    let design = doc.authoring();
    crate::parametric::validate_authoring(&design)?;
    let version = if design
        .tiers
        .iter()
        .flat_map(|tier| &tier.facets)
        .any(|facet| facet.frosted)
    {
        6
    } else if design.tiers.iter().any(|tier| tier.hidden || tier.preform) {
        5
    } else {
        4
    };
    let bytes = serde_json::to_vec_pretty(&NativeFile {
        format: "GemCraft".into(),
        version,
        units: "mm".into(),
        design,
    })
    .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("Design exceeds the 8 MiB native-file limit.".into());
    }
    Ok(bytes)
}
pub fn decode(bytes: &[u8]) -> Result<Document, String> {
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("Design exceeds the 8 MiB native-file limit.".into());
    }
    let file: NativeFile =
        serde_json::from_slice(bytes).map_err(|e| format!("Invalid GemCraft file: {e}"))?;
    if file.format != "GemCraft" || !(1..=6).contains(&file.version) || file.units != "mm" {
        return Err(
            "Unsupported GemCraft format, version or units. The current document was not replaced."
                .into(),
        );
    }
    let doc = Document::from_authoring(file.design)?;
    // A compact input must still fit the native writer after canonicalization.
    encode(&doc)?;
    Ok(doc)
}
pub fn load(path: &Path) -> Result<Document, String> {
    load_file(file_access::open_regular(path).map_err(|e| e.to_string())?)
}

pub fn load_file(file: File) -> Result<Document, String> {
    decode(&file_access::read(
        file,
        MAX_FILE_BYTES,
        "Design exceeds the 8 MiB native-file limit.",
    )?)
}
pub fn backup_path(path: &Path) -> PathBuf {
    let mut p = path.as_os_str().to_owned();
    p.push(".bak");
    PathBuf::from(p)
}
pub fn save(path: &Path, doc: &Document) -> Result<(), String> {
    atomic_write(path, &encode(doc)?, true)
        .map_err(|e| format!("Could not save {}: {e}", path.display()))
}

pub fn atomic_write(path: &Path, bytes: &[u8], backup: bool) -> std::io::Result<()> {
    atomic_write_impl(path, bytes, backup, true)
}

pub fn atomic_create(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    atomic_write_impl(path, bytes, false, false)
}

fn atomic_write_impl(
    path: &Path,
    bytes: &[u8],
    backup: bool,
    replace: bool,
) -> std::io::Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    if !parent.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "Destination folder does not exist",
        ));
    }
    let name = path
        .file_name()
        .ok_or_else(|| std::io::Error::other("Missing filename"))?
        .to_string_lossy();
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temp = parent.join(format!(".{name}.{}.{}.tmp", std::process::id(), nonce));
    let previous = parent.join(format!(".{name}.{}.{}.previous", std::process::id(), nonce));
    let mut owns_temp = false;
    let mut owns_previous = false;
    let result = (|| {
        let target_exists = match fs::symlink_metadata(path) {
            Ok(metadata) if metadata.is_file() && !file_access::is_alias(&metadata) => true,
            Ok(_) => return Err(std::io::Error::other("Destination must be a regular file.")),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
            Err(error) => return Err(error),
        };
        if target_exists && !replace {
            return Err(std::io::ErrorKind::AlreadyExists.into());
        }
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        owns_temp = true;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        if target_exists && backup {
            const MAX_BACKUP: u64 = 512 * 1024 * 1024;
            let source = file_access::open_regular(path)?;
            if source.metadata()?.len() > MAX_BACKUP {
                return Err(std::io::Error::other(
                    "Existing file exceeds the backup size limit. Choose a new filename.",
                ));
            }
            let mut target = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&previous)?;
            owns_previous = true;
            if std::io::copy(&mut source.take(MAX_BACKUP + 1), &mut target)? > MAX_BACKUP {
                return Err(std::io::Error::other(
                    "Existing file grew past the backup size limit.",
                ));
            }
            target.sync_all()?;
            drop(target);
            move_atomic(&previous, &backup_path(path), true)?;
            owns_previous = false;
        }
        if replace && target_exists {
            replace_atomic(&temp, path)
        } else {
            move_atomic(&temp, path, false)
        }
    })();
    if result.is_err() && owns_temp {
        let _ = fs::remove_file(&temp);
    }
    if result.is_err() && owns_previous {
        let _ = fs::remove_file(&previous);
    }
    result
}
#[cfg(windows)]
fn wide(path: &Path) -> std::io::Result<Vec<u16>> {
    use std::os::windows::ffi::OsStrExt;
    let full = std::path::absolute(path)?;
    let mut result: Vec<u16> = full.as_os_str().encode_wide().collect();
    if result.contains(&0) {
        return Err(std::io::Error::other("Invalid filename"));
    }
    result.push(0);
    Ok(result)
}
#[cfg(windows)]
fn replace_atomic(source: &Path, destination: &Path) -> std::io::Result<()> {
    use windows_sys::Win32::Storage::FileSystem::ReplaceFileW;
    let (source, destination) = (wide(source)?, wide(destination)?);
    // Both paths are NUL-terminated and live for the duration of the Win32 call.
    let ok = unsafe {
        ReplaceFileW(
            destination.as_ptr(),
            source.as_ptr(),
            std::ptr::null(),
            0,
            std::ptr::null(),
            std::ptr::null(),
        )
    };
    if ok == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}
#[cfg(windows)]
fn move_atomic(source: &Path, destination: &Path, replace: bool) -> std::io::Result<()> {
    use windows_sys::Win32::Storage::FileSystem::{
        MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
    };
    let (source, destination) = (wide(source)?, wide(destination)?);
    let flags = MOVEFILE_WRITE_THROUGH
        | if replace {
            MOVEFILE_REPLACE_EXISTING
        } else {
            0
        };
    let ok = unsafe { MoveFileExW(source.as_ptr(), destination.as_ptr(), flags) };
    if ok == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}
#[cfg(not(windows))]
fn replace_atomic(source: &Path, destination: &Path) -> std::io::Result<()> {
    fs::rename(source, destination)
}
#[cfg(not(windows))]
fn move_atomic(source: &Path, destination: &Path, replace: bool) -> std::io::Result<()> {
    if replace {
        fs::rename(source, destination)
    } else {
        fs::hard_link(source, destination)?;
        let _ = fs::remove_file(source);
        Ok(())
    }
}
