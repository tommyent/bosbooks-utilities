//! Finds the person's tools and runs the project's own commands.
use crate::failure::{Failure, conflict, diagnose, failure, last_lines};
use crate::os::{self, Env, in_folder, shell_env, tool};
use std::env;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Output;
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    Clone,
    Update,
    Install,
    SignIn,
    Deploy,
    Address,
    Allow,
    Save,
    Remove,
}

impl Step {
    pub const UPDATE: &[Step] = &[Step::Update, Step::Install, Step::Deploy];
    pub const INSTALL: &[Step] = &[Step::Clone, Step::Install, Step::SignIn, Step::Deploy, Step::Address];
    pub const BACKUP: &[Step] = &[Step::Install, Step::Allow, Step::Save, Step::Remove];

    pub fn name(self) -> &'static str {
        match self {
            Step::Clone => "Download BosBooks",
            Step::Update => "Get the latest BosBooks",
            Step::Install => "Install what it needs",
            Step::SignIn => "Sign in to Cloudflare",
            Step::Deploy => "Put it online",
            Step::Address => "Tell BosBooks its address",
            Step::Allow => "Give the backup access",
            Step::Save => "Save it on this Mac",
            Step::Remove => "Remove the access again",
        }
    }

    pub fn command_line(self) -> &'static str {
        match self {
            Step::Clone => "git clone",
            Step::Update => "pnpm run update:freshbos",
            Step::Install => "pnpm install",
            Step::SignIn => "pnpm exec cf auth login",
            Step::Deploy => "pnpm run deploy",
            Step::Address => "pnpm exec cf workers secrets update APP_URL",
            Step::Allow => "pnpm exec cf workers secrets bulk-edit",
            Step::Save => "pnpm run backup",
            Step::Remove => "pnpm exec cf workers secrets delete BACKUP_TOKEN",
        }
    }
}

pub enum Event {
    Started(Step),
    Done(Step),
    /// All output so far.
    Output(String),
    /// A new install is online, at this address when deploy's output shows one.
    Online(Option<String>),
    /// This folder's BosBooks is at this address.
    Address(String),
    /// A backup is in this folder.
    Saved(PathBuf),
}

/// Output as text, without terminal color codes.
pub fn plain(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' && chars.peek() == Some(&'[') {
            chars.next();
            for c in chars.by_ref() {
                if ('@'..='~').contains(&c) {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

pub fn broke(e: io::Error) -> Failure {
    failure("The app couldn't start the next step", &format!("This Mac reported: {e}."), String::new())
}

/// One run of several commands in one folder. Output goes to `log`, a file rather than a pipe,
/// so a running command isn't cut off if the app quits.
pub struct Run<'a> {
    pub folder: &'a Path,
    pub vars: Env,
    pub log: &'a Path,
    on: &'a dyn Fn(Event),
}

impl<'a> Run<'a> {
    pub fn new(shell: &str, folder: &'a Path, log: &'a Path, on: &'a dyn Fn(Event)) -> Result<Self, Failure> {
        let vars = shell_env(shell);
        if let Some(dir) = log.parent() {
            fs::create_dir_all(dir).map_err(broke)?;
        }
        File::create(log).map_err(broke)?;
        Ok(Run { folder, vars, log, on })
    }

    /// Runs one command to its end: its exit code when it failed, and what it printed.
    pub fn command(&self, program: &str, args: &[&str]) -> Result<(Option<i32>, bool, String), Failure> {
        let start = fs::metadata(self.log).map_err(broke)?.len() as usize;
        let file = os::log(self.log).map_err(broke)?;
        let mut child = tool(program, self.folder, &self.vars)
            .args(args)
            .stdout(file.try_clone().map_err(broke)?)
            .stderr(file)
            .spawn()
            .map_err(broke)?;
        let mut shown = start;
        loop {
            let status = child.try_wait().map_err(broke)?;
            let bytes = fs::read(self.log).map_err(broke)?;
            if bytes.len() != shown {
                shown = bytes.len();
                (self.on)(Event::Output(plain(&bytes)));
            }
            if let Some(status) = status {
                return Ok((status.code(), status.success(), plain(bytes.get(start..).unwrap_or_default())));
            }
            thread::sleep(Duration::from_millis(150));
        }
    }

    /// Runs a step's command and returns what it printed.
    pub fn step(&self, step: Step, program: &str, args: &[&str]) -> Result<String, Failure> {
        (self.on)(Event::Started(step));
        let (code, ok, output) = self.command(program, args)?;
        if ok {
            (self.on)(Event::Done(step));
            return Ok(output);
        }
        // A clash left from an earlier try makes the script ask for a commit or stash, and git
        // refuses to stash clashing files.
        if step == Step::Update
            && let Ok(out) = self.quiet("git", &["diff", "--name-only", "--diff-filter=U"])
            && out.status.success()
            && !out.stdout.is_empty()
        {
            return Err(conflict(self.folder, &plain(&out.stdout)));
        }
        Err(diagnose(step, code, &output, self.folder))
    }

    /// A question the app asks for itself, kept out of the shown output.
    pub fn quiet(&self, program: &str, args: &[&str]) -> io::Result<Output> {
        tool(program, self.folder, &self.vars).args(args).output()
    }

    /// The project's own tools, with Cloudflare's cf among them.
    pub fn install_tools(&self) -> Result<(), Failure> {
        self.step(Step::Install, "pnpm", &["install"])?;
        // Without the project's own copy, `pnpm exec cf` would run any other cf on this Mac.
        if !self.folder.join("node_modules/.bin/cf").exists() {
            return Err(failure(
                "BosBooks didn't install completely",
                "Cloudflare's tool, cf, is missing from the folder after installing. Try again.",
                String::new(),
            ));
        }
        Ok(())
    }
}

/// Runs the project's three update commands in order and stops at the first that fails.
pub fn update(shell: &str, folder: &Path, log: &Path, on: impl Fn(Event)) -> Result<(), Failure> {
    let run = Run::new(shell, folder, log, &on)?;
    // Each build writes src/routeTree.gen.ts again with other line endings than Git on Windows gave it. Git
    // then calls the file changed, and the update script refuses to run. When no file really differs, this
    // only makes Git look again.
    if cfg!(windows)
        && let Ok(out) = run.quiet("git", &["diff", "--name-only"])
        && out.status.success()
        && out.stdout.is_empty()
    {
        let _ = run.quiet("git", &["add", "--update"]);
    }
    run.step(Step::Update, "pnpm", &["run", "update:freshbos"])?;
    run.step(Step::Install, "pnpm", &["install"])?;
    let output = run.step(Step::Deploy, "pnpm", &["run", "deploy"])?;
    if let Some(address) = address(&output) {
        on(Event::Address(address));
    }
    Ok(())
}

/// Random bytes from the app's own Node, written as `form`: "hex" or "base64".
pub fn random(bytes: usize, form: &str) -> io::Result<String> {
    let script = format!("process.stdout.write(crypto.randomBytes({bytes}).toString('{form}'))");
    let out = tool("node", &env::temp_dir(), &Env::new()).args(["-e", &script]).output()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.status.success() && !text.is_empty() { Ok(text) } else { Err(io::Error::other("Node made no random key")) }
}

/// The two secrets a new BosBooks gets with its first deploy.
#[derive(Clone)]
pub struct Keys {
    pub encryption: String,
    pub setup: String,
}

impl Keys {
    pub fn new() -> io::Result<Keys> {
        Ok(Keys { encryption: random(32, "base64")?, setup: random(16, "hex")? })
    }
}

/// Secrets on disk for cf, readable only by this person, and deleted when dropped.
pub struct SecretsFile(pub PathBuf);

impl SecretsFile {
    pub fn write(path: PathBuf, json: &serde_json::Value) -> io::Result<SecretsFile> {
        // Left behind only if the app was killed while cf read it.
        let _ = fs::remove_file(&path);
        let mut options = File::options();
        options.write(true).create_new(true);
        // On Windows, the app's own data folder is readable only by this person already.
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&path)?;
        let secrets = SecretsFile(path);
        file.write_all(json.to_string().as_bytes())?;
        Ok(secrets)
    }
}

impl Drop for SecretsFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// The address in what `cf deploy` prints: "Deployed freshbos triggers (1.02 sec)", then one
/// target a line. cf draws a "│" down the left of both.
fn address(output: &str) -> Option<String> {
    output
        .lines()
        .skip_while(|l| !(l.contains("Deployed") && l.contains("triggers")))
        .map(|l| l.trim_matches(|c: char| c == '│' || c.is_whitespace()))
        .find(|l| l.starts_with("https://"))
        .map(String::from)
}

/// Installs a new BosBooks into `folder`, which is empty or holds the clone of an earlier try.
pub fn install(
    shell: &str,
    repo: Option<&str>,
    folder: &Path,
    log: &Path,
    keys: &Keys,
    on: impl Fn(Event),
) -> Result<(), Failure> {
    if repo.is_none() {
        on(Event::Done(Step::Clone));
    }
    let run = Run::new(shell, folder, log, &on)?;
    if let Some(repo) = repo {
        // Finder's own file would make git refuse an otherwise empty folder.
        let _ = fs::remove_file(folder.join(".DS_Store"));
        run.step(Step::Clone, "git", &["clone", repo, "."])?;
    }
    run.install_tools()?;
    run.step(Step::SignIn, "pnpm", &["exec", "cf", "auth", "login"])?;

    // Deploying over a BosBooks that is already online would replace its encryption key, and its
    // saved settings could never be read again. So deploy only when Cloudflare says that no such
    // Worker exists (its code 10007).
    let out = run.quiet("pnpm", &["exec", "cf", "workers", "secrets", "list"]).map_err(broke)?;
    let text = plain(&[out.stdout, out.stderr].concat());
    if out.status.success() {
        return Err(failure(
            "This Cloudflare account already has BosBooks",
            "Installing again would lock the BosBooks that is already online out of its saved settings, so nothing was put online. To update it, choose its folder with Change… and press Update. If it's left from an install that never finished, delete the Worker named freshbos in the Cloudflare dashboard, then try again.",
            String::new(),
        ));
    }
    if !text.contains("10007") {
        let mut f = failure(
            "The app couldn't check your Cloudflare account",
            "Before installing, the app makes sure no BosBooks is online there already. That check failed, so nothing was put online. These are the last lines it printed:",
            String::new(),
        );
        f.lines = last_lines(&text);
        return Err(f);
    }

    let secrets = serde_json::json!({"SETTINGS_ENCRYPTION_KEY": keys.encryption, "SETUP_TOKEN": keys.setup});
    let secrets = SecretsFile::write(log.with_file_name("first-deploy-secrets.json"), &secrets).map_err(broke)?;
    let output = run.step(Step::Deploy, "pnpm", &["run", "deploy", "--secrets-file", &secrets.0.to_string_lossy()])?;
    drop(secrets);

    let address = address(&output);
    on(Event::Online(address.clone()));
    let Some(address) = address else {
        let mut f = failure(
            "BosBooks is online, but its address wasn't found",
            "Open the Cloudflare dashboard, then Workers & Pages, then freshbos to see it. These are the last lines the deploy printed:",
            String::new(),
        );
        f.lines = last_lines(&output);
        return Err(f);
    };
    // Set on the Worker, not in cloudflare.config.ts as the docs do: that file is tracked by git,
    // and a changed file makes the next update refuse to run.
    let set = ["exec", "cf", "workers", "secrets", "update", "APP_URL", "--type", "secret_text", "--text", &address];
    run.step(Step::Address, "pnpm", &set).map_err(|_| {
        failure(
            "BosBooks is online, but doesn't know its address yet",
            "It works, but links in the emails it sends need the address. Paste this into Terminal to set it.",
            in_folder(folder, &format!("pnpm {}", set.join(" "))),
        )
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn stand_in(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("test-projects").join(name)
    }

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("bosbooks-utilities-tests/{}/{name}", std::process::id()))
    }

    /// Runs a project; returns the steps that finished, the shown output and the result.
    fn run(folder: &Path, shell: &str) -> (Vec<Step>, String, Result<(), Failure>) {
        let seen = Mutex::new((Vec::new(), String::new()));
        // Its own log: tests run at the same time, some on the same stand-in.
        static RUNS: AtomicUsize = AtomicUsize::new(0);
        let log = temp(&format!("run-{}.log", RUNS.fetch_add(1, Ordering::Relaxed)));
        let result = update(shell, folder, &log, |event| match event {
            Event::Done(step) => seen.lock().unwrap().0.push(step),
            Event::Output(text) => seen.lock().unwrap().1 = text,
            _ => {}
        });
        let (done, output) = seen.into_inner().unwrap();
        (done, output, result)
    }

    /// Checks one failing stand-in: how many steps finished, the title, and part of the fix.
    fn fails(name: &str, steps_done: usize, title: &str, fix: &str) {
        let (done, _, result) = run(&stand_in(name), "/bin/zsh");
        let failure = result.unwrap_err();
        assert_eq!((failure.title.as_str(), done.len()), (title, steps_done), "{failure:?}");
        let text = format!("{}\n{}\n{}", failure.message, failure.command, failure.lines);
        assert!(text.contains(fix), "no {fix:?} in {failure:?}");
    }

    #[test]
    fn works() {
        let (done, output, result) = run(&stand_in("works"), "/bin/zsh");
        assert_eq!((done, result), (Step::UPDATE.to_vec(), Ok(())));
        assert!(output.contains("Updated to Freshbos") && output.contains("Deployed freshbos"), "{output}");
    }
    /// A login shell like that of a Mac with no Git, Node or pnpm of its own, and no Git settings.
    #[cfg(unix)]
    fn bare_shell(name: &str) -> PathBuf {
        let home = temp(name);
        fs::create_dir_all(&home).unwrap();
        let shell = home.join("shell");
        fs::write(&shell, format!("#!/bin/sh\nHOME='{}' PATH=/usr/bin:/bin exec /bin/sh -c \"$2\"\n", home.display())).unwrap();
        fs::set_permissions(&shell, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        shell
    }
    /// The settings of a person who has none of their own, and their home folder.
    fn bare(name: &str) -> (Env, PathBuf) {
        #[cfg(unix)]
        let vars = shell_env(bare_shell(name).to_str().unwrap());
        #[cfg(windows)]
        let vars = vec![("HOME".to_string(), temp(name).display().to_string())];
        fs::create_dir_all(temp(name)).unwrap();
        (vars, temp(name))
    }
    /// Runs a command the way a person pastes it, on a computer without Git, Node or pnpm.
    fn paste(line: &str, home: &Path) -> Output {
        let mut command = if cfg!(windows) { Command::new("powershell.exe") } else { Command::new("/bin/sh") };
        if cfg!(windows) {
            command.args(["-NoProfile", "-Command", line]).env("PATH", r"C:\Windows\System32");
        } else {
            command.args(["-c", line]).env_clear().env("PATH", "/usr/bin:/bin");
        }
        command.env("HOME", home).output().unwrap()
    }
    fn printed(program: &str, args: &[&str], vars: &Env) -> String {
        let out = tool(program, &env::temp_dir(), vars).args(args).output().unwrap();
        String::from_utf8([out.stdout, out.stderr].concat()).unwrap()
    }
    #[test]
    fn brings_its_own_git_node_and_pnpm() {
        let (vars, _) = bare("bare");
        for name in ["git", "node", "pnpm", "bash"] {
            if cfg!(unix) && name == "bash" {
                continue; // macOS has one.
            }
            if cfg!(windows) {
                let found = printed("where.exe", &[name], &vars).replace('/', r"\");
                assert!(found.lines().next().unwrap().contains(r"tools\windows\"), "{name} is {found:?}");
                continue;
            }
            let found = printed("sh", &["-c", &format!("command -v {name}")], &vars);
            assert!(found.contains("/tools/app/"), "{name} is {found:?}");
        }
        #[cfg(unix)]
        {
            let (done, _, result) = run(&stand_in("works"), bare_shell("bare-works").to_str().unwrap());
            assert_eq!((done, result), (Step::UPDATE.to_vec(), Ok(())));
        }
    }
    #[test]
    fn git_has_a_name_to_commit_with_unless_the_person_set_one() {
        let (vars, home) = bare("name");
        assert_eq!(printed("git", &["config", "user.email"], &vars).trim(), "bosbooks-utilities@localhost");
        fs::write(home.join(".gitconfig"), "[user]\n\temail = me@example.com\n").unwrap();
        assert_eq!(printed("git", &["config", "user.email"], &vars).trim(), "me@example.com");
    }
    #[test]
    fn a_pasted_command_works_without_the_persons_own_tools() {
        let folder = temp("pasted/it's here");
        fs::create_dir_all(&folder).unwrap();
        let command = in_folder(&folder, "pnpm --version");
        let out = paste(&command, &temp("pasted"));
        assert!(out.status.success(), "{command}: {out:?}");
        // In a folder that is gone, the command must not run somewhere else.
        let out = paste(&in_folder(&temp("pasted/gone"), "pnpm --version"), &temp("pasted"));
        assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    }
    #[test]
    fn uncommitted_changes() {
        fails("uncommitted-changes", 0, "You have unsaved changes to BosBooks", "git stash");
    }
    /// Follows the message on a Mac without Git: set the changes aside, then bring them back.
    #[test]
    fn changes_set_aside_can_be_brought_back() {
        let (vars, home) = bare("stash-home");
        let folder = temp("stash");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("a.txt"), "1").unwrap();
        for args in [&["init", "-q"][..], &["add", "."], &["commit", "-qm", "1"]] {
            assert!(tool("git", &folder, &vars).args(args).output().unwrap().status.success());
        }
        fs::write(folder.join("a.txt"), "mine").unwrap();
        let f = diagnose(Step::Update, Some(1), "Commit or stash your changes first.", &folder);
        let pasted = |line: &str| {
            let out = paste(line, &home);
            assert!(out.status.success(), "{line}: {out:?}");
        };
        pasted(&f.command);
        assert_eq!(fs::read_to_string(folder.join("a.txt")).unwrap(), "1");
        assert!(f.message.contains("paste the same line again with “ pop” added at the end"), "{}", f.message);
        pasted(&format!("{} pop", f.command));
        assert_eq!(fs::read_to_string(folder.join("a.txt")).unwrap(), "mine");
    }
    #[test]
    fn conflicts() {
        fails("conflicts", 0, "The update clashes with your own changes", "cloudflare.config.ts\nsrc/client/app.tsx");
    }
    #[test]
    fn signed_out() {
        fails("signed-out", 2, "You need to sign in to Cloudflare", "pnpm exec cf auth login");
    }
    #[test]
    fn sign_in_expired() {
        fails("sign-in-expired", 2, "You need to sign in to Cloudflare", "pnpm exec cf auth login");
    }
    #[test]
    fn deploy_fails_partway() {
        fails("deploy-fails-partway", 2, "The deploy didn't finish", "connection reset by the server");
    }
    #[test]
    fn daily_limit() {
        fails("daily-limit", 2, "Cloudflare's daily limit is reached", "midnight UTC");
    }
    #[test]
    fn unknown_failure() {
        fails("unknown-failure", 0, "Something went wrong", "something nobody has seen before");
    }

    #[test]
    fn shows_exactly_what_the_command_printed() {
        let folder = stand_in("conflicts");
        let (_, shown, _) = run(&folder, "/bin/zsh");
        let direct = tool("sh", &folder, &shell_env("/bin/zsh"))
            .args(["-c", "pnpm run update:freshbos 2>&1"])
            .output()
            .unwrap();
        assert_eq!(shown, String::from_utf8(direct.stdout).unwrap());
    }

    /// A clash left from an earlier try: the script now only says to commit or stash.
    #[test]
    fn leftover_conflict() {
        let folder = temp("leftover");
        fs::create_dir_all(&folder).unwrap();
        fs::copy(stand_in("uncommitted-changes/package.json"), folder.join("package.json")).unwrap();
        fs::copy(stand_in("uncommitted-changes/update.sh"), folder.join("update.sh")).unwrap();
        let script = "git init -q -b main . && git config user.name t && git config user.email t@example.com \
            && git config commit.gpgsign false && git config core.hooksPath /dev/null \
            && echo 1 > a.txt && git add a.txt && git commit -qm 1 \
            && git checkout -qb theirs && echo 2 > a.txt && git commit -qam 2 \
            && git checkout -q main && echo 3 > a.txt && git commit -qam 3; git merge -q theirs; test -n \"$(git diff --name-only --diff-filter=U)\"";
        assert!(tool("sh", &folder, &Env::new()).args(["-c", script]).status().unwrap().success());
        let failure = run(&folder, "/bin/zsh").2.unwrap_err();
        assert_eq!((failure.title.as_str(), failure.lines.as_str()), ("The update clashes with your own changes", "a.txt"));
        assert!(failure.command.ends_with("git reset --hard"));
        // The reset reaches further than the files listed.
        assert!(failure.message.contains("in every file"), "{}", failure.message);
    }

    /// What a build does to src/routeTree.gen.ts on Windows must not stop the next update.
    #[cfg(windows)]
    #[test]
    fn other_line_endings_are_not_a_change() {
        let folder = temp("endings");
        fs::create_dir_all(&folder).unwrap();
        for file in ["package.json", "update.sh", "deploy.sh"] {
            fs::copy(stand_in("works").join(file), folder.join(file)).unwrap();
        }
        fs::write(folder.join("a.txt"), "1\r\n2\r\n").unwrap();
        let vars = Env::new();
        let script = "git init -q . && git config core.autocrlf true && git add . && git commit -qm 1";
        assert!(tool("sh", &folder, &vars).args(["-c", script]).status().unwrap().success());
        let status = || {
            let out = tool("git", &folder, &vars).args(["status", "--porcelain", "--untracked-files=no"]).output().unwrap();
            String::from_utf8(out.stdout).unwrap()
        };
        fs::write(folder.join("a.txt"), "1\n2\n").unwrap();
        assert_eq!(status(), " M a.txt\n");
        assert_eq!(run(&folder, "").2, Ok(()));
        assert_eq!(status(), "");
        fs::write(folder.join("a.txt"), "1\n3\n").unwrap();
        assert_eq!(run(&folder, "").2, Ok(()));
        assert_eq!(status(), " M a.txt\n");
    }

    /// Installs from a bare repo made from a stand-in, into a folder two levels down. Returns the
    /// folder, the steps done, the address and the result.
    fn install_from(name: &str, folder_name: &str) -> (PathBuf, Vec<Step>, Option<String>, Result<(), Failure>) {
        let base = temp(folder_name);
        let folder = base.join("My Sites/freshbos");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(".DS_Store"), "").unwrap();
        let script = stand_in("stand-in-github.sh");
        let made = tool("sh", &base, &Env::new()).args([script.as_os_str(), name.as_ref(), base.join("github").as_os_str()]).output().unwrap();
        assert!(made.status.success(), "{made:?}");
        let repo = String::from_utf8(made.stdout).unwrap();
        let seen = Mutex::new((Vec::new(), None));
        let keys = Keys { encryption: "test-key".into(), setup: "test-code".into() };
        // The space checks that the secrets file's path reaches deploy in one piece.
        let log = base.join("App Data/last-update.log");
        let result = install("/bin/zsh", Some(repo.trim()), &folder, &log, &keys, |event| match event {
            Event::Done(step) => seen.lock().unwrap().0.push(step),
            Event::Online(address) => seen.lock().unwrap().1 = address,
            _ => {}
        });
        assert!(!log.with_file_name("first-deploy-secrets.json").exists(), "the secrets file is still there");
        let (done, address) = seen.into_inner().unwrap();
        (folder, done, address, result)
    }

    /// The stand-in's deploy itself fails unless it gets a private file with both secrets.
    #[test]
    fn install_works() {
        let (folder, done, address, result) = install_from("install-works", "i-works");
        assert_eq!((done, result), (Step::INSTALL.to_vec(), Ok(())));
        assert_eq!(address.as_deref(), Some("https://freshbos.stand-in.workers.dev"));
        assert_eq!(crate::project::check(&folder), Ok(()));
        // The next Update refuses if a tracked file changed.
        let status = tool("git", &folder, &Env::new()).args(["status", "--porcelain", "--untracked-files=no"]).output().unwrap();
        assert_eq!(String::from_utf8(status.stdout).unwrap(), "");
        assert!(fs::read_to_string(folder.join("calls.txt")).unwrap().contains("APP_URL --type secret_text --text https://freshbos.stand-in.workers.dev"));
    }
    #[test]
    fn install_signed_out() {
        let (_, done, _, result) = install_from("install-signed-out", "i-signed-out");
        let f = result.unwrap_err();
        assert_eq!((f.title.as_str(), done.len()), ("You need to sign in to Cloudflare", 2));
        assert!(f.command.ends_with("pnpm exec cf auth login"));
    }
    #[test]
    fn install_without_r2() {
        let (_, done, _, result) = install_from("install-no-r2", "i-no-r2");
        assert_eq!((result.unwrap_err().title.as_str(), done.len()), ("Turn on file storage at Cloudflare first", 3));
    }
    #[test]
    fn install_without_a_workers_dev_name() {
        let f = install_from("install-no-subdomain", "i-no-subdomain").3.unwrap_err();
        assert_eq!((f.title.as_str(), f.lines.as_str()), ("Pick your workers.dev name first", "https://dash.cloudflare.com/0123456789abcdef/workers/onboarding"));
    }
    #[test]
    fn install_never_deploys_over_an_existing_bosbooks() {
        let (folder, _, _, result) = install_from("install-already-online", "i-online");
        assert_eq!(result.unwrap_err().title, "This Cloudflare account already has BosBooks");
        assert!(!fs::read_to_string(folder.join("calls.txt")).unwrap().contains("deploy"));
    }
    #[test]
    fn install_rechecks_after_signing_in_again() {
        let (folder, _, _, result) = install_from("install-no-r2", "i-retry");
        assert_eq!(result.unwrap_err().title, "Turn on file storage at Cloudflare first");
        // The second sign-in selects an account that already has BosBooks.
        fs::copy(stand_in("install-already-online/cf/cf.sh"), folder.join("cf/cf.sh")).unwrap();
        let keys = Keys { encryption: "test-key".into(), setup: "test-code".into() };
        let result = install("/bin/zsh", None, &folder, &temp("i-retry/log"), &keys, |_| {});
        assert_eq!(result.unwrap_err().title, "This Cloudflare account already has BosBooks");
        let calls = fs::read_to_string(folder.join("calls.txt")).unwrap();
        assert_eq!(calls.matches("deploy --secrets-file").count(), 1);
    }
    #[test]
    fn install_clone_fails() {
        let folder = temp("i-clone/My Sites/freshbos");
        fs::create_dir_all(&folder).unwrap();
        let keys = Keys { encryption: "k".into(), setup: "s".into() };
        let result = install("/bin/zsh", Some("/nowhere/freshbos.git"), &folder, &temp("i-clone/log"), &keys, |_| {});
        assert_eq!(result.unwrap_err().title, "BosBooks couldn't be downloaded");
    }

    #[test]
    fn keys_have_the_documented_sizes_and_the_file_is_private() {
        let keys = Keys::new().unwrap();
        assert_eq!((keys.encryption.len(), keys.setup.len()), (44, 32));
        assert_ne!(keys.setup, Keys::new().unwrap().setup);
        fs::create_dir_all(temp("private")).unwrap();
        let file = SecretsFile::write(temp("private/secrets.json"), &serde_json::json!({})).unwrap();
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&fs::metadata(&file.0).unwrap().permissions()) & 0o777, 0o600);
        assert!(file.0.exists());
    }
}
