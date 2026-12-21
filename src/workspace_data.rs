//! Portable workspace preferences and bounded native-design browsing.
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub angle_decimals: usize,
    pub print_layout: crate::printing::Layout,
    pub default_gear: u32,
    pub designs_folder: Option<PathBuf>,
    pub datavue_folder: Option<PathBuf>,
    /// Last Design Library folder chosen by the user; opened by default until changed.
    pub design_library_folder: Option<PathBuf>,
    pub restore_clean_session: bool,
    pub system_open: bool,
    pub default_author: String,
    pub recent: Vec<PathBuf>,
    /// Interface theme id; empty or unknown falls back to the default theme.
    pub theme: String,
    /// Graphics processor name for the interface and gem render; empty means
    /// the system default. Applied when GemCraft starts.
    pub render_gpu: String,
    /// Pairing key for the phone / tablet companion; empty until first shared.
    /// Kept so a paired device reconnects after a restart.
    pub bench_key: String,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            angle_decimals: 2,
            print_layout: crate::printing::Layout::Modern,
            default_gear: 96,
            designs_folder: None,
            datavue_folder: None,
            design_library_folder: None,
            restore_clean_session: false,
            system_open: true,
            default_author: String::new(),
            recent: vec![],
            theme: String::new(),
            render_gpu: String::new(),
            bench_key: String::new(),
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct CleanSession {
    pub version: u32,
    pub design: crate::parametric::Authoring,
    pub path: Option<PathBuf>,
}
impl CleanSession {
    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = crate::file_access::read_path(path, 8 * 1024 * 1024, "Session exceeds 8 MiB.")?;
        let session: Self = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if ![1, 2].contains(&session.version) {
            return Err("Unsupported clean-session version.".into());
        }
        crate::parametric::validate_authoring(&session.design)?;
        Ok(session)
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        crate::parametric::validate_authoring(&self.design)?;
        crate::persistence::atomic_write(
            path,
            &serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?,
            false,
        )
        .map_err(|e| e.to_string())
    }
}
impl Preferences {
    pub fn validate(&self) -> Result<(), String> {
        if !(2..=4).contains(&self.angle_decimals)
            || !crate::gears::is_supported(self.default_gear)
            || self.recent.len() > 12
            || self.default_author.len() > 512
            || self.theme.len() > 64
            || self.render_gpu.len() > 256
            || [&self.datavue_folder, &self.design_library_folder]
                .into_iter()
                .flatten()
                .any(|p| !p.is_absolute() || p.as_os_str().len() > 4096)
        {
            return Err("Preferences require 2–4 angle decimals, a listed standard gear (maximum 360), absolute folder paths, and at most 12 recent files.".into());
        }
        Ok(())
    }
    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = crate::file_access::read_path(path, 65536, "Preferences exceed 64 KiB.")?;
        let p: Self = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        p.validate()?;
        Ok(p)
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        crate::persistence::atomic_write(
            path,
            &serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?,
            false,
        )
        .map_err(|e| e.to_string())
    }
    pub fn remember(&mut self, path: PathBuf) {
        self.recent.retain(|p| p != &path);
        self.recent.insert(0, path);
        self.recent.truncate(12);
    }
}
#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub directory: bool,
    pub name: String,
}
pub fn list_designs(folder: &Path) -> Result<(Vec<Entry>, bool), String> {
    let mut entries = vec![];
    let mut truncated = false;
    for (count, item) in fs::read_dir(folder)
        .map_err(|e| format!("{}: {e}", folder.display()))?
        .enumerate()
    {
        if count >= 10000 {
            truncated = true;
            break;
        }
        let item = item.map_err(|e| e.to_string())?;
        let kind = item.file_type().map_err(|e| e.to_string())?;
        // Do not follow directory symlinks/junctions automatically.
        if kind.is_dir()
            || (kind.is_file()
                && item.path().extension().is_some_and(|e| {
                    ["gemcraft", "gcs", "gem", "asc"]
                        .iter()
                        .any(|s| e.eq_ignore_ascii_case(s))
                }))
        {
            entries.push(Entry {
                path: item.path(),
                directory: kind.is_dir(),
                name: item.file_name().to_string_lossy().into_owned(),
            });
        }
        if entries.len() >= 2000 {
            truncated = true;
            break;
        }
    }
    entries.sort_by(|a, b| {
        b.directory
            .cmp(&a.directory)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok((entries, truncated))
}
