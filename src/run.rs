//! Finds the person's tools and runs the project's own three commands.
use crate::failure::{Failure, diagnose, missing};
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;
use std::{env, thread};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    Update,
    Install,
    Deploy,
}

impl Step {
    pub const ALL: [Step; 3] = [Step::Update, Step::Install, Step::Deploy];

    fn args(self) -> &'static [&'static str] {
        match self {
            Step::Update => &["run", "update:freshbos"],
            Step::Install => &["install"],
            Step::Deploy => &["run", "deploy"],
        }
    }

    pub fn command_line(self) -> &'static str {
        match self {
            Step::Update => "pnpm run update:freshbos",
            Step::Install => "pnpm install",
            Step::Deploy => "pnpm run deploy",
        }
    }
}

pub enum Event {
    Started(Step),
    Done(Step),
    /// All output so far.
    Output(String),
}

type Env = Vec<(String, String)>;

/// A command in its own session: no terminal, so nothing can stop to ask a question the person
/// can't see. cf then prints an error instead of prompting.
fn detached(program: &str) -> Command {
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

/// The environment of the person's login shell. An app opened from Finder doesn't get it, and
/// PATH there is what finds mise, Homebrew, nvm, Volta and pnpm.
fn shell_env() -> Env {
    const MARK: &str = "FRESHBOS-UPDATER-ENV\n";
    let shell = env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    let child = detached(&shell)
        .args(["-ilc", "echo FRESHBOS-UPDATER-ENV; /usr/bin/env -0"])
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

/// `program` in the project folder with the person's environment. Rust looks `program` up in the
/// PATH set here, not the app's own.
fn tool(program: &str, folder: &Path, vars: &Env) -> Command {
    let mut command = detached(program);
    command.current_dir(folder).envs(vars.iter().cloned()).env("NO_COLOR", "1");
    command
}

fn check_tools(folder: &Path, vars: &Env) -> Result<(), Failure> {
    for name in ["git", "node", "pnpm"] {
        match tool(name, folder, vars).arg("--version").output() {
            Ok(out) if out.status.success() => {}
            // Without Apple's command line tools, /usr/bin/git exists but only fails.
            Ok(_) if name == "git" => return Err(missing(name)),
            Ok(out) => {
                let text = [out.stdout, out.stderr].concat();
                return Err(diagnose(None, out.status.code(), &plain(&text), folder));
            }
            Err(_) => return Err(missing(name)),
        }
    }
    Ok(())
}

/// Output as text, without terminal color codes.
fn plain(bytes: &[u8]) -> String {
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

/// Runs the three commands in order and stops at the first that fails. Output goes to `log`, a
/// file rather than a pipe, so a running command isn't cut off if the app quits.
pub fn update(folder: &Path, log: &Path, on: impl Fn(Event)) -> Result<(), Failure> {
    let vars = shell_env();
    check_tools(folder, &vars)?;
    let broke = |e: io::Error| Failure {
        title: "The update couldn't start".into(),
        message: format!("This Mac reported: {e}."),
        ..Failure::default()
    };
    if let Some(dir) = log.parent() {
        fs::create_dir_all(dir).map_err(broke)?;
    }
    File::create(log).map_err(broke)?;
    let mut shown = 0;
    for step in Step::ALL {
        on(Event::Started(step));
        let start = fs::metadata(log).map_err(broke)?.len() as usize;
        let file = File::options().append(true).open(log).map_err(broke)?;
        let mut child = tool("pnpm", folder, &vars)
            .args(step.args())
            .stdout(file.try_clone().map_err(broke)?)
            .stderr(file)
            .spawn()
            .map_err(broke)?;
        let (status, bytes) = loop {
            let status = child.try_wait().map_err(broke)?;
            let bytes = fs::read(log).map_err(broke)?;
            if bytes.len() != shown {
                shown = bytes.len();
                on(Event::Output(plain(&bytes)));
            }
            if let Some(status) = status {
                break (status, bytes);
            }
            thread::sleep(Duration::from_millis(150));
        };
        if !status.success() {
            let output = plain(bytes.get(start..).unwrap_or_default());
            return Err(diagnose(Some(step), status.code(), &output, folder));
        }
        on(Event::Done(step));
    }
    Ok(())
}
