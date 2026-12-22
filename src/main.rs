mod failure;
mod project;
mod run;

use run::Event;
use slint::{CloseRequestResponse, ComponentHandle, Model, VecModel, Weak};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::thread;

slint::include_modules!();

fn waiting() -> slint::ModelRc<StepState> {
    Rc::new(VecModel::from(vec![StepState::Waiting; run::Step::ALL.len()])).into()
}

/// Accepts the folder or says why not. A refused folder leaves the current one in place.
fn use_folder(app: &App, folder: &Path) {
    let result = project::check(folder).and_then(|()| {
        project::remember(folder).map_err(|e| format!("The app couldn't remember that folder: {e}."))
    });
    match result {
        Ok(()) => {
            app.set_folder(folder.display().to_string().into());
            app.set_folder_problem("".into());
            app.set_failure(FailureText::default());
            app.set_finished(false);
            app.set_output("".into());
            app.set_steps(waiting());
        }
        Err(why) => app.set_folder_problem(why.into()),
    }
}

fn show(app: &App, event: Event) {
    match event {
        Event::Started(step) => app.get_steps().set_row_data(step as usize, StepState::Running),
        Event::Done(step) => app.get_steps().set_row_data(step as usize, StepState::Done),
        Event::Output(text) => app.set_output(text.into()),
    }
}

fn start_update(app: &App) {
    let folder = PathBuf::from(app.get_folder().as_str());
    // The folder may have been moved or changed since it was picked.
    if let Err(why) = project::check(&folder) {
        app.set_folder_problem(why.into());
        return;
    }
    app.set_folder_problem("".into());
    app.set_failure(FailureText::default());
    app.set_finished(false);
    app.set_output("".into());
    app.set_steps(waiting());
    app.set_running(true);
    let weak = app.as_weak();
    thread::spawn(move || {
        let log = project::data_dir().join("last-update.log");
        let result = run::update(&folder, &log, |event| {
            let _ = weak.upgrade_in_event_loop(|app| show(&app, event));
        });
        let _ = weak.upgrade_in_event_loop(|app| finish(&app, result));
    });
}

fn finish(app: &App, result: Result<(), failure::Failure>) {
    app.set_running(false);
    let Err(f) = result else {
        app.set_finished(true);
        return;
    };
    let steps = app.get_steps();
    if let Some(row) = steps.iter().position(|s| s == StepState::Running) {
        steps.set_row_data(row, StepState::Failed);
    }
    app.set_failure(FailureText {
        title: f.title.into(),
        message: f.message.into(),
        command: f.command.into(),
        lines: f.lines.into(),
    });
}

fn choose_folder(weak: Weak<App>) {
    let _ = slint::spawn_local(async move {
        let picked = rfd::AsyncFileDialog::new().set_title("Choose your Freshbos folder").pick_folder().await;
        if let (Some(folder), Some(app)) = (picked, weak.upgrade()) {
            use_folder(&app, folder.path());
        }
    });
}

fn copy(text: &str) {
    if let Ok(mut child) = Command::new("/usr/bin/pbcopy").env("LANG", "en_US.UTF-8").stdin(Stdio::piped()).spawn() {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        let _ = child.wait();
    }
}

fn main() -> Result<(), slint::PlatformError> {
    let app = App::new()?;
    let about = About::new()?;
    app.set_steps(waiting());
    if let Some(folder) = project::remembered() {
        use_folder(&app, &folder);
    }

    let weak = app.as_weak();
    app.on_choose_folder(move || choose_folder(weak.clone()));
    let weak = app.as_weak();
    app.on_update(move || start_update(&weak.unwrap()));
    app.on_copy(|text| copy(&text));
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
    app.run()
}
