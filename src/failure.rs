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

pub fn failure(title: &str, message: &str, command: String) -> Failure {
    Failure { title: title.into(), message: message.into(), command, lines: String::new() }
}

/// `command` as it can be pasted into a new Terminal window.
pub fn in_folder(folder: &Path, command: &str) -> String {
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
            "Freshbos uses Git to download updates. Paste this into Terminal, follow the window that opens, then try again.",
            "xcode-select --install".into(),
        ),
        "node" => failure(
            "Node is missing",
            "Freshbos needs Node to run its update. Download the version marked LTS from nodejs.org, install it, then try again.",
            String::new(),
        ),
        _ => failure(
            "pnpm is missing",
            "Freshbos uses pnpm to install its parts. Paste this into Terminal, wait for it to finish, then try again.",
            "curl -fsSL https://get.pnpm.io/install.sh | sh -".into(),
        ),
    }
}

fn sign_in(folder: &Path) -> Failure {
    failure(
        "You need to sign in to Cloudflare",
        "Your Cloudflare sign-in is missing or has expired, so nothing was put online. Paste this into Terminal, sign in on the page that opens, then try again.",
        in_folder(folder, "pnpm exec cf auth login"),
    )
}

/// The update stopped on files that both the person and Freshbos changed.
pub fn conflict(folder: &Path, files: &str) -> Failure {
    let mut f = failure(
        "The update clashes with your own changes",
        "You and Freshbos changed the same files, so nothing was deployed. Someone who knows Git can combine both versions in the files below and commit them. To cancel this update and go back to your last saved version instead, paste this into Terminal. It also throws away all changes you haven't committed, in every file, not only the ones below.",
        in_folder(folder, "git reset --hard"),
    );
    f.lines = files.trim_end().into();
    f
}

/// `step` is None while the tools are being checked, before the first step.
pub fn diagnose(step: Option<Step>, code: Option<i32>, output: &str, folder: &Path) -> Failure {
    let text = output.to_lowercase();
    let has = |needle: &str| text.contains(needle);

    // wesbos/freshbos#148
    if has("failed to switch pnpm") {
        return failure(
            "pnpm is too old",
            "Your pnpm is too old to start the version Freshbos uses. Paste this into Terminal to update it, then try again.",
            "pnpm self-update".into(),
        );
    }
    // The wording people report (wesbos/freshbos#1178); Cloudflare doesn't document it.
    if has("free tier") && (has("rows written") || has("rows read")) {
        return failure(
            "Cloudflare's daily limit is reached",
            "Cloudflare's free plan allows a set amount of database use a day, and today's is used up. Nothing is broken. The limit resets at midnight UTC: try again after that.",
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
            return conflict(folder, &files.join("\n"));
        }
        if has("commit or stash your changes first") {
            return failure(
                "You have unsaved changes to Freshbos",
                "Some Freshbos files were changed but not committed to Git, so the update stopped before touching them. Paste this into Terminal to set your changes aside, then try again. To bring them back later, run “git stash pop” in the same folder.",
                in_folder(folder, "git stash"),
            );
        }
    }
    if step == Some(Step::Clone) {
        let mut f = failure(
            "Freshbos couldn't be downloaded",
            "Check your internet connection, then try again. If it stops again, these last lines say why.",
            String::new(),
        );
        f.lines = last_lines(output);
        return f;
    }
    if step == Some(Step::SignIn) {
        let mut f = sign_in(folder);
        f.lines = last_lines(output);
        return f;
    }
    if step == Some(Step::Deploy) {
        // docs/deploy-cloudflare.md in Freshbos describes both of these.
        if has("10085") || (has("r2 bucket") && has("not found")) {
            return failure(
                "Turn on file storage at Cloudflare first",
                "Freshbos keeps receipts and logos in Cloudflare's file storage, R2, which isn't turned on for your account. Open dash.cloudflare.com, go to Storage & databases, R2, Overview, and complete the checkout. It asks for a card, but nothing is charged up front. Then try again.",
                String::new(),
            );
        }
        if has("register a workers.dev subdomain") {
            let mut f = failure(
                "Pick your workers.dev name first",
                "Cloudflare needs a name for your account's web addresses before it can put Freshbos online. Open the page below, choose a name, then try again.",
                String::new(),
            );
            f.lines = output
                .split_whitespace()
                .find(|word| word.starts_with("https://dash.cloudflare.com/"))
                .unwrap_or("https://dash.cloudflare.com/?to=/:account/workers-and-pages")
                .into();
            return f;
        }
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
            return sign_in(folder);
        }
        let mut f = failure(
            "The deploy didn't finish",
            "The files on this Mac are ready, but the deploy stopped partway, so your site may not have this version yet. Try again. If it stops at the same place, these last lines say why.",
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_network_problem_is_not_a_missing_sign_in() {
        // cf 1.1.0's text when its sign-in server can't be reached.
        let text = "Your auth token has expired and could not be refreshed because the Cloudflare auth server could not be reached.";
        let f = diagnose(Some(Step::Deploy), Some(1), text, Path::new("/x"));
        assert_eq!(f.title, "The deploy didn't finish");
    }

    #[test]
    fn commands_survive_spaces_and_quotes_in_the_folder() {
        assert_eq!(in_folder(Path::new("/a b/it's"), "git stash"), r"cd '/a b/it'\''s' && git stash");
    }
}
