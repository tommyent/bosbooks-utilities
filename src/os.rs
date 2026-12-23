//! Everything that differs between macOS and Windows.
use std::env;
use std::ffi::OsStr;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub type Env = Vec<(String, String)>;

/// Where the app's own Git, Node and pnpm are.
fn tools() -> PathBuf {
    if cfg!(debug_assertions) {
        return Path::new(env!("CARGO_MANIFEST_DIR")).join(if cfg!(windows) { "tools/windows" } else { "tools/app" });
    }
    let exe = env::current_exe().unwrap_or_default();
    if cfg!(windows) {
        return exe.with_file_name("tools");
    }
    exe.ancestors().nth(2).unwrap_or(Path::new("/")).join("Resources/tools")
}

/// `program` in the project folder with the person's environment and the app's own tools.
pub fn tool(program: &str, folder: &Path, vars: &Env) -> Command {
    let mut command = own(program);
    command.current_dir(folder).envs(vars.iter().cloned()).env("NO_COLOR", "1");
    command
}

pub use here::*;

#[cfg(target_os = "macos")]
mod here {
    use super::*;
    use std::io::{Read, Write};
    use std::os::unix::process::CommandExt;
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    pub const CURL: &[&str] = &["/usr/bin/curl", "-q"];

    /// A command in its own session: no terminal, so nothing can stop to ask a question the person
    /// can't see. cf then prints an error instead of prompting.
    pub fn detached(program: impl AsRef<OsStr>) -> Command {
        let mut command = Command::new(program);
        command.stdin(Stdio::null());
        // SAFETY: setsid is async-signal-safe and touches no memory.
        unsafe {
            command.pre_exec(|| {
                libc::setsid();
                Ok(())
            })
        };
        command
    }

    /// The log, open for a command to add its output.
    pub fn log(path: &Path) -> io::Result<File> {
        File::options().append(true).open(path)
    }

    /// The script that runs a command with the app's own Git, Node and pnpm (scripts/run-tool.sh).
    fn launcher() -> PathBuf {
        tools().join("run")
    }

    pub fn own(program: &str) -> Command {
        let mut command = detached(launcher());
        command.arg(program);
        command
    }

    /// The environment of the person's login shell. An app opened from Finder doesn't get it, and it
    /// can hold what cf needs, such as CLOUDFLARE_ACCOUNT_ID or a proxy.
    pub fn shell_env(shell: &str) -> Env {
        const MARK: &str = "BOSBOOKS-UTILITIES-ENV\n";
        let child = detached(shell)
            .args(["-ilc", "echo BOSBOOKS-UTILITIES-ENV; /usr/bin/env -0"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut child) = child else { return Env::new() };
        let mut stdout = child.stdout.take().expect("stdout is piped");
        let (send, receive) = mpsc::channel();
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = stdout.read_to_end(&mut bytes);
            let _ = send.send(bytes);
        });
        // A startup file that never finishes must not hang the app.
        let bytes = receive.recv_timeout(Duration::from_secs(20)).unwrap_or_default();
        let _ = child.kill();
        let _ = child.wait();
        let text = String::from_utf8_lossy(&bytes);
        let Some((_, vars)) = text.split_once(MARK) else { return Env::new() };
        vars.split('\0')
            .filter_map(|pair| pair.split_once('='))
            .filter(|(name, _)| !matches!(*name, "PWD" | "OLDPWD" | "SHLVL" | "_"))
            .map(|(name, value)| (name.into(), value.into()))
            .collect()
    }

    /// `command` as it can be pasted into a new Terminal window, on a Mac without Git, Node or pnpm.
    pub fn in_folder(folder: &Path, command: &str) -> String {
        let quoted = |path: &Path| format!("'{}'", path.display().to_string().replace('\'', r"'\''"));
        format!("cd {} && {} {command}", quoted(folder), quoted(&launcher()))
    }

    /// The app's sentences are written for the Mac.
    pub fn words(text: &str) -> String {
        text.into()
    }

    pub fn home() -> PathBuf {
        env::var_os("HOME").unwrap_or_default().into()
    }

    pub fn data_dir() -> PathBuf {
        home().join("Library/Application Support/com.tommyent.bosbooks-utilities")
    }

    pub fn copy(text: &str) {
        if let Ok(mut child) = Command::new("/usr/bin/pbcopy").env("LANG", "en_US.UTF-8").stdin(Stdio::piped()).spawn() {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
            let _ = child.wait();
        }
    }

    pub fn open(address: &str) {
        let _ = Command::new("/usr/bin/open").arg(address).status();
    }

    pub fn show_folder(folder: &str) {
        let _ = Command::new("/usr/bin/open").arg("-R").arg(folder).status();
    }
}

#[cfg(windows)]
mod here {
    use super::*;
    use std::io::{Seek, SeekFrom};
    use std::os::windows::process::CommandExt;

    /// Part of Windows. Without the last option it refuses every site when an antivirus program that checks
    /// web traffic shows its own certificates, because nobody can say whether those were withdrawn.
    pub const CURL: &[&str] = &[r"C:\Windows\System32\curl.exe", "-q", "--ssl-revoke-best-effort"];

    /// A command without a console window and without input, so nothing can stop to ask a question
    /// the person can't see. cf then prints an error instead of prompting.
    pub fn detached(program: impl AsRef<OsStr>) -> Command {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut command = Command::new(program);
        command.stdin(Stdio::null()).creation_flags(CREATE_NO_WINDOW);
        command
    }

    /// The log, open for a command to add its output. Not with append(true): Git's sh and everything it
    /// starts can't write to a file opened that way, so each echo fails and its text is lost.
    pub fn log(path: &Path) -> io::Result<File> {
        let mut file = File::options().write(true).open(path)?;
        file.seek(SeekFrom::End(0))?;
        Ok(file)
    }

    /// The same settings as windows/run.cmd, which the pasted commands use. Set here directly,
    /// because a batch file would read the arguments a second time.
    pub fn own(program: &str) -> Command {
        let tools = tools();
        let ours = ["pnpm", "node", r"git\cmd", r"git\usr\bin"].map(|folder| tools.join(folder));
        let theirs = env::var_os("PATH").unwrap_or_default();
        // Ours first: Windows has a bash of its own, which runs inside Linux.
        let path = env::join_paths(ours.into_iter().chain(env::split_paths(&theirs))).unwrap_or(theirs);
        let mut command = detached(program);
        command.env("PATH", path).env("GIT_CONFIG_SYSTEM", tools.join("gitconfig"));
        command
    }

    /// Apps get the person's whole environment on Windows.
    pub fn shell_env(_: &str) -> Env {
        Env::new()
    }

    /// `command` as it can be pasted into a new PowerShell window, on a PC without Git, Node or pnpm.
    pub fn in_folder(folder: &Path, command: &str) -> String {
        let quoted = |path: &Path| format!("'{}'", path.display().to_string().replace('\'', "''"));
        // Stop: without it, the command would run in whatever folder the window is in.
        format!("cd -LiteralPath {} -ErrorAction Stop; & {} {command}", quoted(folder), quoted(&tools().join("run.cmd")))
    }

    /// The app's sentences are written for the Mac.
    pub fn words(text: &str) -> String {
        text.replace("this Mac", "this PC").replace("This Mac", "This PC").replace("Terminal", "PowerShell")
    }

    pub fn home() -> PathBuf {
        env::var_os("USERPROFILE").unwrap_or_default().into()
    }

    pub fn data_dir() -> PathBuf {
        PathBuf::from(env::var_os("LOCALAPPDATA").unwrap_or_default()).join("BosBooks Utilities")
    }

    pub fn copy(text: &str) {
        let _ = arboard::Clipboard::new().and_then(|mut clipboard| clipboard.set_text(text));
    }

    pub fn open(address: &str) {
        let _ = Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", address]).status();
    }

    pub fn show_folder(folder: &str) {
        // Explorer wants the quotes around the path only, and its own kind of slash.
        let _ = Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", folder.replace('/', r"\"))).status();
    }
}
