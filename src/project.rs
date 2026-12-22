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

pub fn data_dir() -> PathBuf {
    let home = env::var_os("HOME").unwrap_or_default();
    PathBuf::from(home).join("Library/Application Support/com.tommyent.freshbos-updater")
}

pub fn remember(folder: &Path) -> io::Result<()> {
    fs::create_dir_all(data_dir())?;
    fs::write(data_dir().join("project"), folder.as_os_str().as_encoded_bytes())
}

pub fn remembered() -> Option<PathBuf> {
    fs::read_to_string(data_dir().join("project")).ok().map(PathBuf::from)
}
