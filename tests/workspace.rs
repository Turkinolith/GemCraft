use gemcraft::workspace_data::{Preferences, list_designs};
use std::{fs, path::PathBuf};
fn folder() -> PathBuf {
    // Tests run in parallel and can read the same clock tick.
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
        "gemcraft-workspace-{}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&path).unwrap();
    path
}
#[test]
fn preferences_are_validated_and_round_trip_in_the_selected_portable_folder() {
    let folder = folder();
    let path = folder.join("preferences.json");
    let mut p = Preferences {
        angle_decimals: 4,
        print_layout: gemcraft::printing::Layout::Classic,
        default_gear: 80,
        designs_folder: Some(folder.clone()),
        design_library_folder: Some(folder.join("DesignLibrary")),
        ..Default::default()
    };
    for i in 0..16 {
        p.remember(folder.join(format!("{i}.gemcraft")));
    }
    p.remember(folder.join("5.gemcraft"));
    assert_eq!(p.recent.len(), 12);
    assert_eq!(p.recent[0], folder.join("5.gemcraft"));
    p.save(&path).unwrap();
    assert_eq!(Preferences::load(&path).unwrap(), p);
    let legacy: Preferences = serde_json::from_str("{\"angle_decimals\":2}").unwrap();
    assert_eq!(legacy.print_layout, gemcraft::printing::Layout::Modern);
    assert_eq!(legacy.design_library_folder, None);
    p.default_gear = 1;
    assert!(p.save(&path).is_err());
    assert_eq!(Preferences::load(&path).unwrap().default_gear, 80);
    fs::remove_dir_all(folder).unwrap();
}
#[test]
fn malformed_preferences_and_missing_destination_do_not_silently_write_elsewhere() {
    let folder = folder();
    let path = folder.join("preferences.json");
    fs::write(&path, b"invalid").unwrap();
    assert!(Preferences::load(&path).is_err());
    assert!(
        Preferences::default()
            .save(&folder.join("missing/preferences.json"))
            .is_err()
    );
    let p = Preferences {
        angle_decimals: 1,
        ..Default::default()
    };
    assert!(p.validate().is_err());
    let relative_library = Preferences {
        design_library_folder: Some("DesignLibrary".into()),
        ..Default::default()
    };
    assert!(relative_library.validate().is_err());
    fs::remove_dir_all(folder).unwrap();
}
#[test]
fn browser_is_nonrecursive_filters_design_formats_and_sorts_folders_first() {
    let folder = folder();
    fs::create_dir(folder.join("Z folder")).unwrap();
    fs::write(folder.join("Z folder/nested.gemcraft"), b"{}").unwrap();
    for name in [
        "z.GEMCRAFT",
        "A.gemcraft",
        "other.asc",
        "backup.gemcraft.bak",
    ] {
        fs::write(folder.join(name), b"{}").unwrap();
    }
    let (entries, truncated) = list_designs(&folder).unwrap();
    assert!(!truncated);
    assert_eq!(entries.len(), 4);
    assert!(entries[0].directory);
    assert_eq!(entries[1].name, "A.gemcraft");
    assert_eq!(entries[2].name, "other.asc");
    assert_eq!(entries[3].name, "z.GEMCRAFT");
    assert!(list_designs(&folder.join("missing")).is_err());
    fs::remove_dir_all(folder).unwrap();
}
