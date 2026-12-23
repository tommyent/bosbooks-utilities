//! Turns what a command printed into a plain message and its fix.
use crate::run::{Step, launcher};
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

/// `command` as it can be pasted into a new Terminal window, on a Mac without Git, Node or pnpm.
pub fn in_folder(folder: &Path, command: &str) -> String {
    let quoted = |path: &Path| format!("'{}'", path.display().to_string().replace('\'', r"'\''"));
    format!("cd {} && {} {command}", quoted(folder), quoted(&launcher()))
}

pub fn last_lines(output: &str) -> String {
    let lines: Vec<&str> = output.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(10)..].join("\n")
}

/// `result` finishes "so …": what didn't happen because of it.
fn sign_in(folder: &Path, result: &str) -> Failure {
    failure(
        "You need to sign in to Cloudflare",
        &format!("Your Cloudflare sign-in is missing or has expired, so {result}. Paste this into Terminal, sign in on the page that opens, then try again."),
        in_folder(folder, "pnpm exec cf auth login"),
    )
}

/// The way to sign in, if that's what cf's output asks for.
pub fn cloudflare_sign_in(folder: &Path, output: &str, result: &str) -> Option<Failure> {
    let text = output.to_lowercase();
    // From cf 1.1.0's source. Its "auth server could not be reached" also says the token
    // expired, but is a network problem that signing in again doesn't fix.
    let signed_out = [
        "no credentials were found",
        "no authentication token found",
        "your auth token has expired",
        "necessary to set a cloudflare_api_token",
        "could not refresh your stored oauth token",
        "not logged in",
    ];
    (!text.contains("auth server could not be reached") && signed_out.iter().any(|s| text.contains(s)))
        .then(|| sign_in(folder, result))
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

pub fn diagnose(step: Step, code: Option<i32>, output: &str, folder: &Path) -> Failure {
    let text = output.to_lowercase();
    let has = |needle: &str| text.contains(needle);

    // The wording people report (wesbos/freshbos#1178); Cloudflare doesn't document it.
    if has("free tier") && (has("rows written") || has("rows read")) {
        return failure(
            "Cloudflare's daily limit is reached",
            "Cloudflare's free plan allows a set amount of database use a day, and today's is used up. Nothing is broken. The limit resets at midnight UTC: try again after that.",
            String::new(),
        );
    }
    if step == Step::Update {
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
                "Some Freshbos files were changed but not committed to Git, so the update stopped before touching them. Paste this into Terminal to set your changes aside, then try again. Keep that line: to bring them back later, paste the same line again with “ pop” added at the end.",
                in_folder(folder, "git stash"),
            );
        }
    }
    if step == Step::Clone {
        let mut f = failure(
            "Freshbos couldn't be downloaded",
            "Check your internet connection, then try again. If it stops again, these last lines say why.",
            String::new(),
        );
        f.lines = last_lines(output);
        return f;
    }
    if step == Step::SignIn {
        let mut f = sign_in(folder, "nothing was put online");
        f.lines = last_lines(output);
        return f;
    }
    if step == Step::Deploy {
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
        if let Some(f) = cloudflare_sign_in(folder, output, "nothing was put online") {
            return f;
        }
        let mut f = failure(
            "The deploy didn't finish",
            "The files on this Mac are ready, but the deploy stopped partway, so your site may not have this version yet. Try again. If it stops at the same place, these last lines say why.",
            String::new(),
        );
        f.lines = last_lines(output);
        return f;
    }
    if step == Step::Save && has("files couldn't be downloaded") {
        return failure(
            "Some files are missing from the backup",
            "All the records are in it, but some uploaded files couldn't be downloaded. The list is in missing-files.txt in the backup's folder. Try again to get a complete one.",
            String::new(),
        );
    }
    if step == Step::Save && has("the backup is incomplete") {
        return failure(
            "The backup didn't finish",
            "Something changed in Freshbos while it was being copied, so nothing was saved. Try again.",
            String::new(),
        );
    }
    let place = step.command_line();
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
        let f = diagnose(Step::Deploy, Some(1), text, Path::new("/x"));
        assert_eq!(f.title, "The deploy didn't finish");
    }

    #[test]
    fn a_mac_that_never_signed_in_is_asked_to() {
        // What cf 1.1.0 printed on a Mac without a Cloudflare sign-in.
        let text = "┌ Error\n│ No authentication token found.\n│\n│ Please set one of the following:\n│   1. Set the CLOUDFLARE_API_TOKEN environment variable\n│   2. Run 'cf auth login' to authenticate via OAuth\n└";
        let f = diagnose(Step::Deploy, Some(1), text, Path::new("/x"));
        assert_eq!(f.title, "You need to sign in to Cloudflare");
    }

    #[test]
    fn commands_survive_spaces_and_quotes_in_the_folder() {
        let command = in_folder(Path::new("/a b/it's"), "git stash");
        assert!(command.starts_with(r"cd '/a b/it'\''s' && '/") && command.ends_with("/run' git stash"), "{command}");
    }
}
