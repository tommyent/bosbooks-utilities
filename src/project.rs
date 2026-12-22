//! The one Freshbos folder the app updates: checking it, and remembering it.
use std::path::{Path, PathBuf};
use std::{env, fs, io};

/// Err holds the sentence to show the person.
pub fn check(folder: &Path) -> Result<(), String> {
    let text = fs::read_to_string(folder.join("package.json")).map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            "That folder isn't a Freshbos project: it has no package.json file. Choose the folder you installed Freshbos into.".to_string()
        } else {
            format!("The package.json file in that folder can't be read: {e}.")
        }
    })?;
    let package: serde_json::Value = serde_json::from_str(&text)
        .map_err(|_| "The package.json file in that folder is damaged, so the app can't tell whether it's Freshbos.".to_string())?;
    match package["name"].as_str() {
        Some("freshbos") => {}
        Some(other) => return Err(format!("That folder holds a different project, “{other}”, not Freshbos.")),
        None => return Err("That folder holds a project without a name, so it isn't Freshbos.".into()),
    }
    for script in ["update:freshbos", "deploy"] {
        if !package["scripts"][script].is_string() {
            return Err(format!("That copy of Freshbos has no “{script}” command, so this app can't update it."));
        }
    }
    Ok(())
}

/// Whether a new Freshbos can go into this folder: it's empty, or an earlier install got as far
/// as downloading into it. Err holds the sentence to show the person.
pub fn check_install(folder: &Path, downloaded: bool) -> Result<(), String> {
    if downloaded {
        return check(folder);
    }
    let mut entries = fs::read_dir(folder).map_err(|e| format!("That folder can't be read: {e}."))?;
    // Finder leaves .DS_Store in folders that look empty.
    if entries.all(|entry| entry.is_ok_and(|e| e.file_name() == ".DS_Store")) {
        return Ok(());
    }
    Err("That folder isn't empty. Make a new, empty folder for Freshbos and choose that.".into())
}

pub fn data_dir() -> PathBuf {
    let home = env::var_os("HOME").unwrap_or_default();
    PathBuf::from(home).join("Library/Application Support/com.tommyent.freshbos-updater")
}

pub fn remember(folder: &Path, data: &Path) -> io::Result<()> {
    fs::create_dir_all(data)?;
    fs::write(data.join("project"), folder.as_os_str().as_encoded_bytes())
}

pub fn remembered(data: &Path) -> Option<PathBuf> {
    fs::read_to_string(data.join("project")).ok().map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stand_in(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("test-projects").join(name)
    }

    #[test]
    fn accepts_freshbos_and_says_why_other_folders_are_refused() {
        assert_eq!(check(&stand_in("works")), Ok(()));
        assert!(check(&stand_in("not-freshbos")).unwrap_err().contains("“my-other-site”"));
        assert!(check(&stand_in("missing-pnpm/bin")).unwrap_err().contains("no package.json"));

        let old = env::temp_dir().join(format!("freshbos-updater-tests/{}/old", std::process::id()));
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("package.json"), r#"{"name":"freshbos","scripts":{"deploy":"x"}}"#).unwrap();
        assert!(check(&old).unwrap_err().contains("no “update:freshbos” command"));
    }

    #[test]
    fn installs_only_into_an_empty_folder_or_an_earlier_try() {
        let empty = env::temp_dir().join(format!("freshbos-updater-tests/{}/empty", std::process::id()));
        fs::create_dir_all(&empty).unwrap();
        fs::write(empty.join(".DS_Store"), "").unwrap();
        assert_eq!(check_install(&empty, false), Ok(()));
        assert!(check_install(&stand_in("install-works"), false).unwrap_err().contains("isn't empty"));
        assert_eq!(check_install(&stand_in("install-works"), true), Ok(()));
        assert!(check_install(&stand_in("not-freshbos"), true).is_err());
        assert!(check_install(&stand_in("missing-pnpm/bin"), false).unwrap_err().contains("isn't empty"));
    }

    #[test]
    fn remembers_the_folder() {
        let data = env::temp_dir().join(format!("freshbos-updater-tests/{}/data", std::process::id()));
        assert_eq!(remembered(&data), None);
        remember(&stand_in("works"), &data).unwrap();
        assert_eq!(remembered(&data), Some(stand_in("works")));
    }
}
