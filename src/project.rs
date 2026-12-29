//! The one BosBooks folder the app updates: checking it, and remembering it.
use crate::os::in_folder;
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{fs, io};

/// A copy downloaded as a ZIP. The app shows a command under this one that gets a copy with history.
pub const NO_HISTORY: &str = "That copy of BosBooks has no Git history, so it can't be updated. That happens when it's downloaded as a ZIP. If this BosBooks isn't online yet, use File → Install BosBooks… instead. If it is, paste this into Terminal to get a new copy, then choose the new folder. It's in your home folder, with the name at the end of that line.";

/// The command that gets a new copy into the home folder, under a name that isn't taken.
pub fn new_copy(home: &Path, repo: &str) -> String {
    let mut name = "bosbooks".to_string();
    let mut n = 2;
    while home.join(&name).exists() {
        name = format!("bosbooks-{n}");
        n += 1;
    }
    in_folder(home, &format!("git clone {repo} {name}"))
}

/// Err holds the sentence to show the person.
pub fn check(folder: &Path) -> Result<(), String> {
    let text = fs::read_to_string(folder.join("package.json")).map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            "That folder isn't a BosBooks project: it has no package.json file. Choose the folder you installed BosBooks into.".to_string()
        } else {
            format!("The package.json file in that folder can't be read: {e}.")
        }
    })?;
    let package: serde_json::Value = serde_json::from_str(&text)
        .map_err(|_| "The package.json file in that folder is damaged, so the app can't tell whether it's BosBooks.".to_string())?;
    match package["name"].as_str() {
        Some("freshbos") => {}
        Some(other) => return Err(format!("That folder holds a different project, “{other}”, not BosBooks.")),
        None => return Err("That folder holds a project without a name, so it isn't BosBooks.".into()),
    }
    for script in ["update:freshbos", "deploy"] {
        if !package["scripts"][script].is_string() {
            return Err(format!("That copy of BosBooks has no “{script}” command, so this app can't update it."));
        }
    }
    // The update script works on the whole Git project a folder is in. For a copy without its own
    // history that is none, or some other project of the person's.
    if !folder.join(".git").exists() {
        return Err(NO_HISTORY.into());
    }
    Ok(())
}

/// Whether a new BosBooks can go into this folder: it's empty, or an earlier install got as far
/// as downloading into it. Err holds the sentence to show the person.
pub fn check_install(folder: &Path, downloaded: bool) -> Result<(), String> {
    // @tanstack/router-plugin puts the path between single quotes in the code it writes, so the build fails.
    if folder.to_string_lossy().contains('\'') {
        return Err("BosBooks can't be built in a folder with an apostrophe (') in its path. Choose a folder without one, and check the folders it's in too.".into());
    }
    if downloaded {
        return check(folder);
    }
    let mut entries = fs::read_dir(folder).map_err(|e| format!("That folder can't be read: {e}."))?;
    // Finder leaves .DS_Store in folders that look empty.
    if entries.all(|entry| entry.is_ok_and(|e| e.file_name() == ".DS_Store")) {
        return Ok(());
    }
    Err("That folder isn't empty. Make a new, empty folder for BosBooks and choose that.".into())
}

pub fn remember(folder: &Path, data: &Path) -> io::Result<()> {
    fs::create_dir_all(data)?;
    fs::write(data.join("project"), folder.as_os_str().as_encoded_bytes())
}

pub fn remembered(data: &Path) -> Option<PathBuf> {
    fs::read_to_string(data.join("project")).ok().map(PathBuf::from)
}

/// The address of the BosBooks in `folder`, once the app has seen it.
pub fn remember_site(folder: &Path, site: &str, data: &Path) -> io::Result<()> {
    fs::create_dir_all(data)?;
    fs::write(data.join("site"), [site.as_bytes(), b"\n", folder.as_os_str().as_encoded_bytes()].concat())
}

pub fn remembered_site(folder: &Path, data: &Path) -> Option<String> {
    let text = fs::read_to_string(data.join("site")).ok()?;
    let (site, of) = text.split_once('\n')?;
    (Path::new(of) == folder).then(|| site.into())
}

/// An update that can be undone: the version before it and the one it brought, each with Cloudflare's id.
#[derive(Debug, Clone, PartialEq)]
pub struct Undo {
    pub was: String,
    pub before: String,
    pub now: String,
    pub after: String,
}

/// Keeps the last update of `folder` that can be undone, or forgets it.
pub fn remember_undo(folder: &Path, undo: Option<&Undo>, data: &Path) -> io::Result<()> {
    let file = data.join("last-update");
    let Some(Undo { was, before, now, after }) = undo else {
        return match fs::remove_file(file) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    };
    // Redeploying the same release changes its id but doesn't renew the database restore point.
    let original = remembered_undo(folder, data).filter(|last| last.before == *before)
        .map(|_| fs::metadata(&file)?.modified()).transpose()?;
    fs::write(&file, [format!("{was}\n{before}\n{now}\n{after}\n").as_bytes(), folder.as_os_str().as_encoded_bytes()].concat())?;
    if let Some(time) = original {
        fs::File::options().write(true).open(file)?.set_modified(time)?;
    }
    Ok(())
}

/// The update to undo, for 30 days: as long as BosBooks itself can go back.
pub fn remembered_undo(folder: &Path, data: &Path) -> Option<Undo> {
    let file = data.join("last-update");
    if fs::metadata(&file).ok()?.modified().ok()?.elapsed().is_ok_and(|age| age > Duration::from_secs(30 * 86400)) {
        return None;
    }
    let text = fs::read_to_string(file).ok()?;
    let mut lines = text.splitn(5, '\n').map(String::from);
    let undo = Undo { was: lines.next()?, before: lines.next()?, now: lines.next()?, after: lines.next()? };
    (Path::new(&lines.next()?) == folder).then_some(undo)
}

/// The version of the BosBooks in `folder`.
pub fn version(folder: &Path) -> Option<String> {
    let text = fs::read_to_string(folder.join("package.json")).ok()?;
    let package: serde_json::Value = serde_json::from_str(&text).ok()?;
    package["version"].as_str().map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    fn stand_in(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("test-projects").join(name)
    }

    /// A folder with the stand-in's package.json, and its own Git history or none.
    fn copy_of(name: &str, git: bool) -> PathBuf {
        let folder = env::temp_dir().join(format!("bosbooks-utilities-tests/{}/copy-{name}-{git}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        fs::copy(stand_in(name).join("package.json"), folder.join("package.json")).unwrap();
        if git {
            fs::create_dir_all(folder.join(".git")).unwrap();
        }
        folder
    }

    #[test]
    fn a_new_copy_never_goes_into_a_folder_that_is_there() {
        let home = env::temp_dir().join(format!("bosbooks-utilities-tests/{}/new-copy", std::process::id()));
        fs::create_dir_all(&home).unwrap();
        assert!(new_copy(&home, "repo").ends_with("git clone repo bosbooks"));
        fs::create_dir(home.join("bosbooks")).unwrap();
        fs::create_dir(home.join("bosbooks-2")).unwrap();
        assert!(new_copy(&home, "repo").ends_with("git clone repo bosbooks-3"));
    }

    #[test]
    fn refuses_a_copy_without_its_own_git_history() {
        assert!(check(&copy_of("works", false)).unwrap_err().contains("no Git history"));
        // The stand-ins sit inside this app's own repo, which the update script would work on.
        assert!(check(&stand_in("works")).unwrap_err().contains("no Git history"));
    }

    #[test]
    fn accepts_bosbooks_and_says_why_other_folders_are_refused() {
        assert_eq!(check(&copy_of("works", true)), Ok(()));
        assert!(check(&stand_in("not-bosbooks")).unwrap_err().contains("“my-other-site”"));
        assert!(check(&stand_in("")).unwrap_err().contains("no package.json"));

        let old = env::temp_dir().join(format!("bosbooks-utilities-tests/{}/old", std::process::id()));
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("package.json"), r#"{"name":"freshbos","scripts":{"deploy":"x"}}"#).unwrap();
        assert!(check(&old).unwrap_err().contains("no “update:freshbos” command"));
    }

    #[test]
    fn installs_only_into_an_empty_folder_or_an_earlier_try() {
        let empty = env::temp_dir().join(format!("bosbooks-utilities-tests/{}/empty", std::process::id()));
        fs::create_dir_all(&empty).unwrap();
        fs::write(empty.join(".DS_Store"), "").unwrap();
        assert_eq!(check_install(&empty, false), Ok(()));
        assert!(check_install(&stand_in("install-works"), false).unwrap_err().contains("isn't empty"));
        assert_eq!(check_install(&copy_of("install-works", true), true), Ok(()));
        assert!(check_install(&stand_in("not-bosbooks"), true).is_err());
        assert!(check_install(&stand_in(""), false).unwrap_err().contains("isn't empty"));
        assert!(check_install(&empty.join("Pat's/freshbos"), false).unwrap_err().contains("apostrophe"));
    }

    #[test]
    fn remembers_the_folder() {
        let data = env::temp_dir().join(format!("bosbooks-utilities-tests/{}/data", std::process::id()));
        assert_eq!(remembered(&data), None);
        remember(&stand_in("works"), &data).unwrap();
        assert_eq!(remembered(&data), Some(stand_in("works")));
        remember_site(&stand_in("works"), "https://a.example.com", &data).unwrap();
        assert_eq!(remembered_site(&stand_in("works"), &data).as_deref(), Some("https://a.example.com"));
        assert_eq!(remembered_site(&stand_in("conflicts"), &data), None);
    }
}
