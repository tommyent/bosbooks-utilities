//! Saves a copy of a BosBooks that is online, with the project's own backup command.
use crate::failure::{Failure, cloudflare_sign_in, failure, last_lines};
use crate::os::{CURL, Env, detached, in_folder};
use crate::run::{Event, Run, SecretsFile, Step, broke, plain, random};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::thread;
use std::time::Duration;

/// A running database takes a new secret once it has been quiet for 10 seconds, or after 5 minutes
/// when it is in use (Cloudflare's "Durable Objects code updates"). Asking more often than every
/// 10 seconds would itself keep it in use.
const PAUSE: Duration = if cfg!(test) { Duration::from_millis(20) } else { Duration::from_secs(12) };
const TRIES: usize = 30;

const CODE: &str = "BACKUP_TOKEN";

/// The site in what the person typed: https, and nothing after the name.
pub fn site(typed: &str) -> Option<String> {
    let typed = typed.trim();
    let host = typed.strip_prefix("https://").unwrap_or(typed).split('/').next()?;
    let valid = host.contains('.') && host.chars().all(|c| c.is_ascii_alphanumeric() || ".-:".contains(c));
    valid.then(|| format!("https://{host}"))
}

/// The status and body of a page. The code goes in through stdin, so no process list shows it.
fn get(vars: &Env, url: &str, code: Option<&str>) -> io::Result<(String, String)> {
    let mut child = detached(CURL[0])
        .args(&CURL[1..])
        .args(["-sS", "--max-time", "30", "-w", "\n%{http_code}", "-K", "-", url])
        .envs(vars.iter().cloned())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut stdin = child.stdin.take().expect("stdin is piped");
    if let Some(code) = code {
        writeln!(stdin, "header = \"Authorization: Bearer {code}\"")?;
    }
    drop(stdin);
    let text = String::from_utf8_lossy(&child.wait_with_output()?.stdout).into_owned();
    let (body, status) = text.rsplit_once('\n').unwrap_or_default();
    Ok((status.into(), body.into()))
}

fn is_bosbooks(health: &str) -> bool {
    let health: serde_json::Value = serde_json::from_str(health).unwrap_or_default();
    health["ok"] == true && health["runtime"].is_string() && health["version"].is_string()
}

/// The version that is online at `site`, once the pages and the database both run it.
pub fn version_at(vars: &Env, site: &str) -> Option<String> {
    let (_, text) = get(vars, &format!("{site}/api/health"), None).ok()?;
    if !is_bosbooks(&text) {
        return None;
    }
    let health: serde_json::Value = serde_json::from_str(&text).ok()?;
    let version = health["version"].as_str()?;
    // Older versions only give the first.
    health["worker"]["version"].as_str().is_none_or(|pages| pages == version).then(|| version.into())
}

/// Whether BosBooks has a backup code now.
fn has_code(run: &Run) -> Result<bool, Failure> {
    let out = run.quiet("pnpm", &["exec", "cf", "workers", "secrets", "list"]).map_err(broke)?;
    let text = plain(&[out.stdout, out.stderr].concat());
    if out.status.success() {
        return Ok(text.contains(CODE));
    }
    Err(cloudflare_sign_in(run.folder, &text, "no backup was made").unwrap_or_else(|| {
        let mut f = failure(
            "The app couldn't check your Cloudflare account",
            "No backup was made. These are the last lines the check printed:",
            String::new(),
        );
        f.lines = last_lines(&text);
        f
    }))
}

/// Removes the code, and then the note that says this app added it.
fn remove_code(run: &Run, note: &Path) -> Result<(), Failure> {
    let (_, ok, _) = run.command("pnpm", &["exec", "cf", "workers", "secrets", "delete", CODE, "--force"])?;
    if ok || matches!(has_code(run), Ok(false)) {
        let _ = fs::remove_file(note);
        return Ok(());
    }
    Err(failure(
        "The backup code is still on your BosBooks",
        "The app adds a code for each backup and removes it afterwards, and this time removing it failed. Only this app had the code, and it can only read. The next backup removes it, or paste this into Terminal to do it now.",
        in_folder(run.folder, &format!("pnpm exec cf workers secrets delete {CODE}")),
    ))
}

/// Adds the code and waits until BosBooks accepts it.
fn add_code(run: &Run, site: &str, code: &str) -> Result<(), Failure> {
    let secret = serde_json::json!({"secrets": {CODE: {"name": CODE, "type": "secret_text", "text": code}}});
    let file = SecretsFile::write(run.log.with_file_name("backup-code.json"), &secret).map_err(broke)?;
    let (_, ok, output) =
        run.command("pnpm", &["exec", "cf", "workers", "secrets", "bulk-edit", "--file", &file.0.to_string_lossy()])?;
    drop(file);
    if !ok && output.contains("[10215]") {
        return Err(failure(
            "A backup has to wait for the next update",
            "You went back to an earlier version. Until a newer one is online, Cloudflare doesn't let the app add the code a backup needs, so no backup was made. To save your records now, download a backup in BosBooks under Settings → Backups.",
            String::new(),
        ));
    }
    if !ok {
        return Err(cloudflare_sign_in(run.folder, &output, "no backup was made").unwrap_or_else(|| {
            let mut f = failure("The backup couldn't start", "Cloudflare didn't take the code a backup needs, so no backup was made. These last lines say why.", String::new());
            f.lines = last_lines(&output);
            f
        }));
    }
    let url = format!("{site}/api/admin/export");
    let mut status = String::new();
    for _ in 0..TRIES {
        thread::sleep(PAUSE);
        status = get(&run.vars, &url, Some(code)).map_err(broke)?.0;
        if status == "200" {
            return Ok(());
        }
    }
    Err(failure(
        "BosBooks didn't give the backup access",
        &format!("The app waited 6 minutes, and BosBooks kept answering {status}. No backup was made. If this BosBooks hasn't been updated for a while, press Update first. Then close BosBooks wherever it's open and try again."),
        String::new(),
    ))
}

/// The folder the backup command says it wrote.
fn saved_in(output: &str) -> Option<PathBuf> {
    let line = output.lines().find_map(|l| l.split_once("Backup written to "))?.1;
    Some(line.rsplit_once(" (")?.0.into())
}

/// Saves every record and uploaded file of the BosBooks at `site` into a new folder in `into`.
pub fn save(shell: &str, folder: &Path, site: &str, into: &Path, log: &Path, on: impl Fn(Event)) -> Result<(), Failure> {
    let mut run = Run::new(shell, folder, log, &on)?;
    // Before any code exists, so that it's never sent to some other site.
    let (_, health) = get(&run.vars, &format!("{site}/api/health"), None).map_err(broke)?;
    if !is_bosbooks(&health) {
        return Err(failure(
            "No BosBooks answered at that address",
            &format!("The app looked at {site}. Check the address and your internet connection, then try again."),
            String::new(),
        ));
    }
    on(Event::Address(site.into()));
    run.install_tools()?;

    on(Event::Started(Step::Allow));
    // Left behind only if the app was killed during a backup of this folder.
    let note = log.with_file_name("backup-code-added");
    let ours = fs::read(&note).is_ok_and(|text| text == folder.as_os_str().as_encoded_bytes());
    if has_code(&run)? && !ours {
        return Err(failure(
            "This BosBooks already has a backup code",
            "It may belong to a scheduled backup, so the app left it alone and made no backup. To make one with that code, paste this into Terminal with the code in place of CODE. The backup goes into the backups folder in your BosBooks folder.",
            in_folder(folder, &format!("env BOSBOOKS_BUSINESS= FRESHBOS_BUSINESS= {CODE}=CODE pnpm run backup --url {site} --dest ./backups")),
        ));
    }
    fs::write(&note, folder.as_os_str().as_encoded_bytes()).map_err(broke)?;
    let code = random(32, "hex").map_err(broke)?;
    let result = add_code(&run, site, &code).and_then(|()| {
        on(Event::Done(Step::Allow));
        run.vars.push((CODE.into(), code));
        // The app promises the first business even when the login shell selects another.
        // BosBooks reads the second name in versions before 0.8.26.
        run.vars.push(("BOSBOOKS_BUSINESS".into(), String::new()));
        run.vars.push(("FRESHBOS_BUSINESS".into(), String::new()));
        let output = run.step(Step::Save, "pnpm", &["run", "backup", "--url", site, "--dest", &into.to_string_lossy()])?;
        on(Event::Saved(saved_in(&output).unwrap_or(into.into())));
        Ok(())
    });
    // Whatever happened, the code goes.
    on(Event::Started(Step::Remove));
    let removed = remove_code(&run, &note);
    match (result, removed) {
        (Ok(()), Ok(())) => {
            on(Event::Done(Step::Remove));
            Ok(())
        }
        (Ok(()), Err(f)) => Err(f),
        (Err(f), Ok(())) => {
            on(Event::Done(Step::Remove));
            Err(f)
        }
        (Err(mut f), Err(_)) => {
            f.message += " The code the app added for the backup is still on your BosBooks; the next backup removes it.";
            Err(f)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use crate::os::tool;
    use std::sync::Mutex;

    /// A copy of the backup stand-in, and a site that knows the code the stand-in cf saved.
    /// It accepts the code only from the third time it's asked, as a database in use does.
    fn stand_in(name: &str) -> (PathBuf, String) {
        let folder = std::env::temp_dir().join(format!("bosbooks-utilities-tests/{}/{name}/It's (mine)", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("test-projects/backup-works/.");
        assert!(tool("cp", &folder, &Env::new()).arg("-R").args([&from, &folder]).status().unwrap().success());
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let site = format!("http://{}", server.local_addr().unwrap());
        let secret = folder.join("secret.json");
        thread::spawn(move || {
            let mut asked = 0;
            for stream in server.incoming() {
                let mut stream = stream.unwrap();
                let lines: Vec<String> =
                    BufReader::new(&stream).lines().map(|l| l.unwrap()).take_while(|l| !l.is_empty()).collect();
                let sent = lines.iter().find_map(|l| l.strip_prefix("Authorization: Bearer "));
                let (status, body) = if lines[0].contains("/api/health ") {
                    assert_eq!(sent, None);
                    ("200 OK", r#"{"ok":true,"runtime":"worker","version":"0.8.25"}"#)
                } else {
                    asked += 1;
                    let known = fs::read_to_string(&secret).unwrap_or_default();
                    if asked > 2 && sent.is_some_and(|code| known.contains(code)) { ("200 OK", "[]") } else { ("404 Not Found", "") }
                };
                let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            }
        });
        (folder, site)
    }

    struct Seen {
        done: Vec<Step>,
        saved: Option<PathBuf>,
        output: String,
        result: Result<(), Failure>,
    }

    fn back_up(folder: &Path, site: &str) -> Seen {
        back_up_from("/bin/zsh", folder, site)
    }

    fn back_up_from(shell: &str, folder: &Path, site: &str) -> Seen {
        let data = folder.with_file_name("App Data");
        let into = folder.with_file_name("Backups (all)");
        let seen = Mutex::new((Vec::new(), None, String::new()));
        let result = save(shell, folder, site, &into, &data.join("last-update.log"), |event| {
            let mut seen = seen.lock().unwrap();
            match event {
                Event::Done(step) => seen.0.push(step),
                Event::Saved(path) => seen.1 = Some(path),
                Event::Output(text) => seen.2 = text,
                _ => {}
            }
        });
        assert!(!data.join("backup-code.json").exists(), "the code is still on this Mac");
        let (done, saved, output) = seen.into_inner().unwrap();
        Seen { done, saved, output, result }
    }

    fn calls(folder: &Path) -> String {
        fs::read_to_string(folder.join("calls.txt")).unwrap()
    }

    #[test]
    fn saves_a_backup_and_removes_its_code() {
        let (folder, site) = stand_in("b-works");
        let seen = back_up(&folder, &site);
        assert_eq!((seen.done, seen.result), (Step::BACKUP.to_vec(), Ok(())));
        let saved = seen.saved.unwrap();
        assert_eq!(saved, folder.with_file_name("Backups (all)").join("freshbos-stand-in"));
        let code = fs::read_to_string(saved.join("code-used.txt")).unwrap();
        assert_eq!(code.trim().len(), 64);
        assert!(!seen.output.contains(code.trim()) && !calls(&folder).contains(code.trim()), "the code was shown");
        assert!(!folder.join("secret.json").exists(), "the code is still on the site");
        assert!(!folder.with_file_name("App Data").join("backup-code-added").exists());
    }

    #[cfg(unix)]
    #[test]
    fn covers_the_first_business_whatever_the_login_shell_says() {
        let (folder, site) = stand_in("b-business");
        let shell = folder.join("shell");
        fs::write(&shell, "#!/bin/sh\nBOSBOOKS_BUSINESS=biz_1234567890 exec /bin/sh -c \"export BOSBOOKS_BUSINESS; $2\"\n").unwrap();
        fs::set_permissions(&shell, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        assert_eq!(back_up_from(shell.to_str().unwrap(), &folder, &site).result, Ok(()));
    }

    #[test]
    fn says_why_there_is_no_backup_after_going_back() {
        let (folder, site) = stand_in("b-went-back");
        fs::write(folder.join("went-back"), "").unwrap();
        assert_eq!(back_up(&folder, &site).result.unwrap_err().title, "A backup has to wait for the next update");
    }

    #[test]
    fn a_failed_backup_still_removes_its_code() {
        let (folder, site) = stand_in("b-fails");
        fs::write(folder.join("fail"), "").unwrap();
        let seen = back_up(&folder, &site);
        assert_eq!(seen.result.unwrap_err().title, "Some files are missing from the backup");
        assert_eq!(seen.done, [Step::Install, Step::Allow, Step::Remove]);
        assert!(!folder.join("secret.json").exists(), "the code is still on the site");
    }

    #[test]
    fn someone_elses_code_is_left_alone() {
        let (folder, site) = stand_in("b-theirs");
        fs::write(folder.join("secret.json"), "theirs").unwrap();
        let f = back_up(&folder, &site).result.unwrap_err();
        assert_eq!(f.title, "This BosBooks already has a backup code");
        assert_eq!(fs::read_to_string(folder.join("secret.json")).unwrap(), "theirs");
        let manual = f.command.replace("BACKUP_TOKEN=CODE", "BACKUP_TOKEN=theirs");
        let (shell, flag) = if cfg!(windows) { ("powershell.exe", "-Command") } else { ("/bin/sh", "-c") };
        let result = std::process::Command::new(shell)
            .args([flag, &manual])
            .env("FRESHBOS_BUSINESS", "biz_1234567890")
            .env("BOSBOOKS_BUSINESS", "biz_1234567890")
            .env("FRESHBOS_BACKUP_DIR", "elsewhere")
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
        assert!(folder.join("backups/freshbos-stand-in").is_dir());
    }

    #[test]
    fn a_code_left_by_a_crash_is_replaced_and_removed() {
        let (folder, site) = stand_in("b-crash");
        fs::write(folder.join("secret.json"), "left behind").unwrap();
        let data = folder.with_file_name("App Data");
        fs::create_dir_all(&data).unwrap();
        fs::write(data.join("backup-code-added"), folder.as_os_str().as_encoded_bytes()).unwrap();
        assert_eq!(back_up(&folder, &site).result, Ok(()));
        assert!(!folder.join("secret.json").exists());
    }

    #[test]
    fn a_code_that_cant_be_removed_is_reported_and_remembered() {
        let (folder, site) = stand_in("b-stuck");
        fs::write(folder.join("keep"), "").unwrap();
        let seen = back_up(&folder, &site);
        assert_eq!(seen.result.unwrap_err().title, "The backup code is still on your BosBooks");
        assert!(seen.saved.is_some());
        assert!(folder.with_file_name("App Data").join("backup-code-added").exists());
    }

    #[test]
    fn losing_the_connection_after_saving_reports_cleanup_instead_of_no_backup() {
        let (folder, site) = stand_in("b-offline");
        fs::write(folder.join("offline"), "").unwrap();
        let seen = back_up(&folder, &site);
        assert!(seen.saved.is_some());
        let f = seen.result.unwrap_err();
        assert!(!f.message.contains("No backup was made"), "{f:?}");
        assert!(f.command.contains("secrets delete BACKUP_TOKEN"));
        assert!(folder.with_file_name("App Data").join("backup-code-added").exists());
    }

    #[test]
    fn another_site_never_gets_a_code() {
        let (folder, _) = stand_in("b-other");
        let f = back_up(&folder, "http://127.0.0.1:9").result.unwrap_err();
        assert_eq!(f.title, "No BosBooks answered at that address");
        assert!(!folder.join("calls.txt").exists());
        assert!(!is_bosbooks("<html>hello</html>") && !is_bosbooks(r#"{"ok":true}"#));
    }

    #[test]
    fn reads_an_address_as_people_type_it() {
        let books = Some("https://books.example.com".to_string());
        for typed in ["books.example.com", " https://books.example.com/ ", "https://books.example.com/invoices?x=1"] {
            assert_eq!(site(typed), books, "{typed}");
        }
        for typed in ["", "books", "http://books.example.com", "https://a.com\" -o x", "https://me@a.com"] {
            assert_eq!(site(typed), None, "{typed}");
        }
    }
}
