//! Size-bounded reads and confinement for files named by untrusted data.
use std::{
    fs::{self, File, Metadata},
    io::{self, Read},
    path::{Component, Path, PathBuf},
};

pub fn open_regular(path: &Path) -> io::Result<File> {
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("Expected a regular file."));
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{FILE_TYPE_DISK, GetFileType};
        if unsafe { GetFileType(file.as_raw_handle()) } != FILE_TYPE_DISK {
            return Err(io::Error::other("Expected a disk file."));
        }
    }
    Ok(file)
}

pub fn read(file: File, limit: u64, limit_error: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    if file.metadata().map_err(|e| e.to_string())?.len() > limit {
        return Err(limit_error.into());
    }
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > limit {
        return Err(limit_error.into());
    }
    Ok(bytes)
}

pub fn read_path(path: &Path, limit: u64, limit_error: &str) -> Result<Vec<u8>, String> {
    read(
        open_regular(path).map_err(|e| e.to_string())?,
        limit,
        limit_error,
    )
}

pub fn check_relative(relative: &Path) -> Result<(), String> {
    if relative.as_os_str().is_empty()
        || relative.components().any(|p| match p {
            Component::Normal(name) => !valid_component(name),
            _ => true,
        })
    {
        return Err("Use a regular path inside the selected folder.".into());
    }
    Ok(())
}

pub(crate) fn is_alias(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    metadata.is_symlink()
}

fn valid_component(name: &std::ffi::OsStr) -> bool {
    let Some(name) = name.to_str() else {
        return false;
    };
    if name.ends_with(['.', ' '])
        || name
            .chars()
            .any(|c| c.is_control() || matches!(c, ':' | '/' | '\\'))
    {
        return false;
    }
    let base = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    !matches!(
        base.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) && !base
        .strip_prefix("COM")
        .or_else(|| base.strip_prefix("LPT"))
        .is_some_and(|n| {
            n.chars().count() == 1
                && n.chars()
                    .all(|c| c.is_ascii_digit() || matches!(c, '¹' | '²' | '³'))
        })
}

/// Return the opened file and its checked path. On Windows the final path is
/// obtained from this handle, so a reparse point change cannot redirect a read.
pub fn open_scoped(root: &Path, relative: &Path) -> Result<(File, PathBuf), String> {
    check_relative(relative)?;
    let mut candidate = root.to_path_buf();
    for component in relative.components() {
        candidate.push(component.as_os_str());
        let metadata = fs::symlink_metadata(&candidate).map_err(|e| e.to_string())?;
        if is_alias(&metadata) {
            return Err("Scoped files cannot use links or junctions.".into());
        }
    }
    let candidate = candidate.canonicalize().map_err(|e| e.to_string())?;
    if !candidate.starts_with(root) || !candidate.is_file() {
        return Err("Path does not identify a file inside the selected folder.".into());
    }
    let file = open_regular(&candidate).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    let candidate = final_path(&file).map_err(|e| e.to_string())?;
    if !candidate.starts_with(root) {
        return Err("The opened file is outside the selected folder.".into());
    }
    Ok((file, candidate))
}

#[cfg(windows)]
fn final_path(file: &File) -> io::Result<PathBuf> {
    use std::os::windows::{ffi::OsStringExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::GetFinalPathNameByHandleW;
    let mut path = vec![0u16; 512];
    loop {
        // Normalized DOS-namespace path, matching std::fs::canonicalize.
        let len = unsafe {
            GetFinalPathNameByHandleW(
                file.as_raw_handle(),
                path.as_mut_ptr(),
                path.len() as u32,
                0,
            )
        } as usize;
        if len == 0 {
            return Err(io::Error::last_os_error());
        }
        if len < path.len() {
            return Ok(std::ffi::OsString::from_wide(&path[..len]).into());
        }
        if len > 32768 {
            return Err(io::Error::other(
                "File path exceeds the Windows path limit.",
            ));
        }
        path.resize(len + 1, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoped_design_paths_accept_plain_filenames_and_reject_ambiguous_paths() {
        assert!(check_relative(Path::new("designs/round.gemcraft")).is_ok());
        for name in [
            "../round.gemcraft",
            "NUL.gemcraft",
            "COM¹.gemcraft",
            "round.gemcraft:stream",
            "round.gemcraft.",
        ] {
            assert!(check_relative(Path::new(name)).is_err(), "{name}");
        }
    }
}
