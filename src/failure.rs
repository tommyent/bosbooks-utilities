//! Turns what a command printed into a plain message and its fix.
use crate::run::Step;
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Failure {
    pub title: String,
    pub message: String,
    /// A command to paste into Terminal, or empty.
    pub command: String,
    /// The last lines of output, for failures the app can't fully explain.
    pub lines: String,
}

fn failure(title: &str, message: &str, command: String) -> Failure {
    Failure { title: title.into(), message: message.into(), command, lines: String::new() }
}

/// `command` as it can be pasted into a new Terminal window.
fn in_folder(folder: &Path, command: &str) -> String {
    format!("cd '{}' && {command}", folder.display().to_string().replace('\'', r"'\''"))
}

pub fn last_lines(output: &str) -> String {
    let lines: Vec<&str> = output.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(10)..].join("\n")
}

pub fn missing(tool: &str) -> Failure {
    match tool {
        "git" => failure(
            "Git is missing",
            "Freshbos uses Git to download updates. Paste this into Terminal, follow the window that opens, then press Update again.",
            "xcode-select --install".into(),
        ),
        "node" => failure(
            "Node is missing",
            "Freshbos needs Node to run its update. Download the version marked LTS from nodejs.org, install it, then press Update again.",
            String::new(),
        ),
        _ => failure(
            "pnpm is missing",
            "Freshbos uses pnpm to install its parts. Paste this into Terminal, wait for it to finish, then press Update again.",
            "curl -fsSL https://get.pnpm.io/install.sh | sh -".into(),
        ),
    }
}

/// `step` is None while the tools are being checked, before the first step.
pub fn diagnose(step: Option<Step>, code: Option<i32>, output: &str, folder: &Path) -> Failure {
    let text = output.to_lowercase();
    let has = |needle: &str| text.contains(needle);

    // wesbos/freshbos#148
    if has("failed to switch pnpm") {
        return failure(
            "pnpm is too old",
            "Your pnpm is too old to start the version Freshbos uses. Paste this into Terminal to update it, then press Update again.",
            "pnpm self-update".into(),
        );
    }
    // The wording people report (wesbos/freshbos#1178); Cloudflare doesn't document it.
    if has("free tier") && (has("rows written") || has("rows read")) {
        return failure(
            "Cloudflare's daily limit is reached",
            "Cloudflare's free plan allows a set amount of database use a day, and today's is used up. Nothing is broken. The limit resets at midnight UTC: press Update again after that.",
            String::new(),
        );
    }
    if step == Some(Step::Update) {
        if code == Some(2) {
            let files: Vec<&str> = output
                .lines()
                .skip_while(|l| !l.contains("conflicts with your changes in:"))
                .skip(1)
                .take_while(|l| !l.trim().is_empty() && !l.contains("ELIFECYCLE"))
                .collect();
            let mut f = failure(
                "The update clashes with your own changes",
                "You and Freshbos changed the same files, so nothing was deployed. Someone who knows Git can combine both versions in the files below and commit them. To cancel this update and go back to your last saved version instead, paste this into Terminal. It also discards any fixes started in those files.",
                in_folder(folder, "git reset --hard"),
            );
            f.lines = files.join("\n");
            return f;
        }
        if has("commit or stash your changes first") {
            return failure(
                "You have unsaved changes to Freshbos",
                "Some Freshbos files were changed but not committed to Git, so the update stopped before touching them. Paste this into Terminal to set your changes aside, then press Update again. To bring them back later, run “git stash pop” in the same folder.",
                in_folder(folder, "git stash"),
            );
        }
    }
    if step == Some(Step::Deploy) {
        // From cf 1.1.0's source. Its "auth server could not be reached" also says the token
        // expired, but is a network problem that signing in again doesn't fix.
        let signed_out = [
            "no credentials were found",
            "your auth token has expired",
            "necessary to set a cloudflare_api_token",
            "could not refresh your stored oauth token",
            "not logged in",
        ];
        if !has("auth server could not be reached") && signed_out.iter().any(|s| has(s)) {
            return failure(
                "You need to sign in to Cloudflare",
                "Your Cloudflare sign-in is missing or has expired, so the new version isn't live yet. Paste this into Terminal, sign in on the page that opens, then press Update again.",
                in_folder(folder, "pnpm exec cf auth login"),
            );
        }
        let mut f = failure(
            "The deploy didn't finish",
            "The update is on this Mac, but the deploy stopped partway, so your site may still run the old version. Press Update to try again. If it stops at the same place, these last lines say why.",
            String::new(),
        );
        f.lines = last_lines(output);
        return f;
    }
    let place = step.map_or("checking your tools", |s| s.command_line());
    let mut f = failure(
        "Something went wrong",
        &format!("It stopped at “{place}”. The app doesn't recognise this problem. These are the last lines it printed:"),
        String::new(),
    );
    f.lines = last_lines(output);
    f
}
