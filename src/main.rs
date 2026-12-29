// Without this, Windows opens a console window beside the app.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod backup;
mod failure;
mod os;
mod project;
mod run;
#[cfg(target_os = "macos")]
mod sparkle;
#[cfg(any(windows, test))]
mod updates;

use run::{Event, Keys, Step};
use slint::{CloseRequestResponse, ComponentHandle, Model, ModelRc, SharedString, VecModel, Weak};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread;
use std::time::Duration;

#[cfg(target_os = "macos")]
use sparkle::Updater;
#[cfg(windows)]
use updates::Updater;

slint::include_modules!();

const REPO: &str = "https://github.com/wesbos/freshbos.git";

fn steps(app: &App) -> &'static [Step] {
    match (app.get_installing(), app.get_backing_up(), app.get_going_back()) {
        (true, _, _) => Step::INSTALL,
        (_, true, _) => Step::BACKUP,
        (_, _, true) => Step::GO_BACK,
        _ => Step::UPDATE,
    }
}

/// Clears the last run and shows the current mode's steps as waiting.
fn reset(app: &App) {
    let names: Vec<SharedString> = steps(app).iter().map(|s| os::words(s.name()).into()).collect();
    app.set_steps(Rc::new(VecModel::from(vec![StepState::Waiting; names.len()])).into());
    app.set_step_names(ModelRc::new(VecModel::from(names)));
    app.set_folder_problem("".into());
    app.set_folder_command("".into());
    app.set_failure(FailureText::default());
    app.set_finished(false);
    app.set_online(false);
    app.set_site_problem("".into());
    app.set_saved("".into());
    app.set_output("".into());
}

/// Says why a folder can't be used, with a command that helps if there is one.
fn refuse(app: &App, why: &str) {
    app.set_folder_problem(os::words(why).into());
    let command = if why == project::NO_HISTORY { project::new_copy(&os::home(), &app.get_repo()) } else { String::new() };
    app.set_folder_command(command.into());
}

/// Accepts the folder or says why not. A refused folder leaves the current one in place.
fn use_folder(app: &App, folder: &Path) {
    let result = project::check(folder).and_then(|()| {
        project::remember(folder, &os::data_dir()).map_err(|e| format!("The app couldn't remember that folder: {e}."))
    });
    match result {
        Ok(()) => {
            app.set_installing(false);
            app.set_backing_up(false);
            app.set_going_back(false);
            app.set_folder(folder.display().to_string().into());
            app.set_site(project::remembered_site(folder, &os::data_dir()).unwrap_or_default().into());
            offer_going_back(app);
            reset(app);
        }
        Err(why) => refuse(app, &why),
    }
}

/// The address this folder's BosBooks answered at, whatever is in the address field now.
fn site(app: &App) -> Option<String> {
    project::remembered_site(Path::new(app.get_folder().as_str()), &os::data_dir())
}

/// Shows the way back when the last update of this folder can be undone.
fn offer_going_back(app: &App) {
    let undo = project::remembered_undo(Path::new(app.get_folder().as_str()), &os::data_dir());
    // Without its address the app can't check that the earlier version answers.
    app.set_can_go_back(undo.is_some() && site(app).is_some());
    if let Some(undo) = undo {
        app.set_earlier(format!("BosBooks {}", undo.was).into());
    }
}

/// Gets ready to install into the folder, or says why not. Nothing runs until Install is pressed.
fn use_new_folder(app: &App, folder: &Path) {
    let keys = project::check_install(folder, false)
        .and_then(|()| Keys::new().map_err(|e| format!("This Mac couldn't make the secret keys: {e}.")));
    match keys {
        Ok(keys) => {
            app.set_installing(true);
            app.set_backing_up(false);
            app.set_going_back(false);
            app.set_folder(folder.display().to_string().into());
            app.set_encryption_key(keys.encryption.into());
            app.set_setup_code(keys.setup.into());
            app.set_address("".into());
            reset(app);
        }
        Err(why) => refuse(app, &why),
    }
}

fn show(app: &App, event: Event) {
    let set = |step: Step, state: StepState| {
        if let Some(row) = steps(app).iter().position(|s| *s == step) {
            app.get_steps().set_row_data(row, state);
        }
    };
    match event {
        Event::Started(step) => set(step, StepState::Running),
        Event::Done(step) => set(step, StepState::Done),
        Event::Output(text) => app.set_output(text.into()),
        Event::Address(site) => {
            // An address the person gave may be their own domain; an update only knows Cloudflare's.
            if app.get_backing_up() || app.get_site().is_empty() {
                // Only saves typing it again.
                let _ = project::remember_site(Path::new(app.get_folder().as_str()), &site, &os::data_dir());
                app.set_site(site.into());
            }
        }
        Event::Saved(folder) => app.set_saved(folder.display().to_string().into()),
        Event::Online(address) => {
            if let Some(site) = &address {
                let _ = project::remember_site(Path::new(app.get_folder().as_str()), site, &os::data_dir());
            }
            app.set_address(address.unwrap_or_default().into());
            app.set_online(true);
            if let Err(e) = project::remember(Path::new(app.get_folder().as_str()), &os::data_dir()) {
                app.set_folder_problem(format!("The app couldn't remember this folder: {e}.").into());
            }
        }
    }
}

/// Runs a job away from the window, and shows what it reports.
fn launch(app: &App, job: impl FnOnce(&str, &Path, &dyn Fn(Event)) -> Result<(), failure::Failure> + Send + 'static) {
    reset(app);
    app.set_running(true);
    let weak = app.as_weak();
    thread::spawn(move || {
        let log = os::data_dir().join("last-update.log");
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
        let on = |event| {
            let _ = weak.upgrade_in_event_loop(|app| show(&app, event));
        };
        let result = job(&shell, &log, &on);
        let _ = weak.upgrade_in_event_loop(|app| finish(&app, result));
    });
}

fn back_up(app: &App, into: &Path) {
    let folder = PathBuf::from(app.get_folder().as_str());
    if let Err(why) = project::check(&folder) {
        refuse(app, &why);
        return;
    }
    let Some(site) = backup::site(&app.get_site()) else { return };
    let into = into.to_path_buf();
    launch(app, move |shell, log, on| backup::save(shell, &folder, &site, &into, log, on));
}

fn go_back(app: &App) {
    let folder = PathBuf::from(app.get_folder().as_str());
    if let Err(why) = project::check(&folder) {
        refuse(app, &why);
        return;
    }
    let (Some(undo), Some(site)) = (project::remembered_undo(&folder, &os::data_dir()), site(app)) else { return };
    launch(app, move |shell, log, on| run::go_back(shell, &folder, &site, &undo, log, on));
}

fn start(app: &App) {
    if app.get_backing_up() {
        app.set_backing_up(false);
        reset(app);
    }
    let folder = PathBuf::from(app.get_folder().as_str());
    let installing = app.get_installing();
    // The folder may have been moved or changed since it was picked.
    let downloaded = installing && app.get_steps().row_data(0) == Some(StepState::Done);
    if let Err(why) = if installing { project::check_install(&folder, downloaded) } else { project::check(&folder) } {
        refuse(app, &why);
        return;
    }
    let keys = Keys { encryption: app.get_encryption_key().into(), setup: app.get_setup_code().into() };
    let repo = app.get_repo().to_string();
    let site = site(app);
    launch(app, move |shell, log, on| {
        if installing {
            run::install(shell, (!downloaded).then_some(repo.as_str()), &folder, log, &keys, on)
        } else {
            run::update(shell, &folder, site.as_deref(), log, on)
        }
    });
}

fn finish(app: &App, result: Result<(), failure::Failure>) {
    app.set_running(false);
    offer_going_back(app);
    let Err(f) = result else {
        app.set_finished(true);
        return;
    };
    let steps = app.get_steps();
    for (row, state) in steps.iter().enumerate() {
        if state == StepState::Running {
            steps.set_row_data(row, StepState::Failed);
        }
    }
    app.set_failure(FailureText {
        title: f.title.into(),
        message: f.message.into(),
        command: f.command.into(),
        lines: f.lines.into(),
    });
}

fn choose_folder(weak: Weak<App>, title: &'static str, then: fn(&App, &Path)) {
    let _ = slint::spawn_local(async move {
        let picked = rfd::AsyncFileDialog::new().set_title(title).pick_folder().await;
        if let (Some(folder), Some(app)) = (picked, weak.upgrade()) {
            then(&app, folder.path());
        }
    });
}

/// Change… while installing: a folder that holds BosBooks already is one to update, any other one to install into.
fn use_any_folder(app: &App, folder: &Path) {
    if project::check(folder).is_ok() { use_folder(app, folder) } else { use_new_folder(app, folder) }
}

/// A path or address as the window shows it.
fn short(text: &str, home: &str) -> String {
    if let Some(address) = text.strip_prefix("https://") {
        return address.trim_end_matches(".git").into();
    }
    match text.strip_prefix(home) {
        Some(rest) if !home.is_empty() && rest.starts_with('/') => format!("~{rest}"),
        _ => text.into(),
    }
}

fn main() -> Result<(), slint::PlatformError> {
    let app = App::new()?;
    let about = About::new()?;
    about.set_version(env!("CARGO_PKG_VERSION").into());
    // Windows has no short name for the home folder that people know.
    let home = if cfg!(windows) { String::new() } else { os::home().display().to_string() };
    app.on_short(move |text| short(&text, &home).into());
    // BosBooks's update script reads the same variable; the stand-ins set it.
    app.set_repo(std::env::var("FRESHBOS_UPSTREAM_URL").unwrap_or_else(|_| REPO.into()).into());
    reset(&app);
    if let Some(folder) = project::remembered(&os::data_dir()) {
        use_folder(&app, &folder);
    }

    let weak = app.as_weak();
    app.on_choose_folder(move || {
        if weak.unwrap().get_installing() {
            choose_folder(weak.clone(), "Choose an empty folder for BosBooks", use_any_folder);
        } else {
            choose_folder(weak.clone(), "Choose your BosBooks folder", use_folder);
        }
    });
    let weak = app.as_weak();
    app.on_choose_new_folder(move || {
        choose_folder(weak.clone(), "Choose an empty folder for BosBooks", use_new_folder);
    });
    let weak = app.as_weak();
    app.on_keys_saved(move || {
        let app = weak.unwrap();
        use_folder(&app, Path::new(app.get_folder().as_str()));
    });
    let weak = app.as_weak();
    app.on_start(move || start(&weak.unwrap()));
    let weak = app.as_weak();
    app.on_plan_backup(move || {
        let app = weak.unwrap();
        app.set_backing_up(true);
        reset(&app);
    });
    let weak = app.as_weak();
    app.on_back_up(move || {
        let app = weak.unwrap();
        if backup::site(&app.get_site()).is_none() {
            app.set_site_problem("That isn't a web address the app can use. It looks like https://books.example.com.".into());
            return;
        }
        app.set_site_problem("".into());
        choose_folder(weak.clone(), "Choose where to save the backup", back_up);
    });
    let weak = app.as_weak();
    app.on_plan_going_back(move || {
        let app = weak.unwrap();
        app.set_going_back(true);
        reset(&app);
    });
    let weak = app.as_weak();
    app.on_go_back(move || go_back(&weak.unwrap()));
    let weak = app.as_weak();
    app.on_stay(move || {
        let app = weak.unwrap();
        app.set_going_back(false);
        reset(&app);
    });
    let weak = app.as_weak();
    app.on_open_backups(move || {
        if let Some(site) = site(&weak.unwrap()) {
            os::open(&format!("{site}/settings/backups"));
        }
    });
    app.on_show_folder(|folder| os::show_folder(&folder));
    app.on_copy(|text| os::copy(&text));
    app.on_open(|address| {
        if address.starts_with("https://") {
            os::open(&address);
        }
    });
    app.on_show_about(move || {
        let _ = about.show();
    });
    // Closing the window quits the app, which would skip the steps still to come.
    let weak = app.as_weak();
    app.window().on_close_requested(move || match weak.upgrade() {
        Some(app) if app.get_running() => CloseRequestResponse::KeepWindowShown,
        _ => {
            let _ = slint::quit_event_loop();
            CloseRequestResponse::HideWindow
        }
    });
    let weak = app.as_weak();
    // Once the main window is up, so that a question about updates opens in front of it.
    slint::Timer::single_shot(Duration::from_secs(1), move || {
        let Some(app) = weak.upgrade() else { return };
        let Some(updater) = Updater::start(&app) else { return };
        updater.busy(app.get_busy());
        app.on_busy_changed(move |busy| updater.busy(busy));
    });
    app.run()
}

#[cfg(test)]
mod tests {
    use super::short;

    #[test]
    fn shows_paths_and_addresses_shortly() {
        assert_eq!(short("/Users/you/freshbos", "/Users/you"), "~/freshbos");
        assert_eq!(short("/Users/younger/freshbos", "/Users/you"), "/Users/younger/freshbos");
        assert_eq!(short("/Volumes/Disk/freshbos", ""), "/Volumes/Disk/freshbos");
        assert_eq!(short("https://github.com/wesbos/freshbos.git", "/Users/you"), "github.com/wesbos/freshbos");
    }
}
