mod accounts;
mod activity;
mod agents;
mod changes;
mod cli;
mod database;
mod editor;
mod environment;
mod error;
mod events;
mod hooks;
mod island;
mod localhost;
mod log;
mod memory;
mod notices;
mod process;
mod projects;
mod redact;
mod settings;
mod shell;
mod terminal;
mod validate;

use std::{
    env,
    ffi::{c_char, CStr},
    path::{Path, PathBuf},
    sync::Arc,
    thread,
};

use tauri::{
    menu::{AboutMetadata, Menu, MenuItem, PredefinedMenuItem, Submenu},
    AppHandle, Manager, RunEvent, Window, WindowEvent,
};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

use accounts::SignIns;
use agents::Runtime;
use changes::Unsaved;
use database::Database;
use localhost::Monitor;
use shell::Shells;

const MAIN_WINDOW: &str = "main";
const QUIT: &str = "quit";

/// The folder and database of the data from when the app was called SYNVEX, and CLAWDESK before that.
const FORMER: [(&str, &str); 2] = [(".synvex", "synvex.db"), (".clawdesk", "clawdesk.db")];
const SYNVEX: &CStr = c"ge.synvex.desktop";

// Defined in macos-overlay/Bridge.swift. Must be called on the main thread.
extern "C" {
    fn crewisle_is_open(bundle: *const c_char) -> bool;
}

/// Where everything Crewisle owns lives: `~/.crewisle`, or `CREWISLE_HOME` when it is set.
pub struct DataDir(PathBuf);

impl DataDir {
    fn locate() -> Option<Self> {
        let chosen = env::var_os("CREWISLE_HOME").map(PathBuf::from).filter(|path| path.is_absolute());
        chosen.map(Self).or_else(|| Some(Self::below(&env::home_dir()?)))
    }

    /// Data from before the app was renamed stays where it is and is used from there. The
    /// sign-ins in the Keychain are tied to the paths in it, so moving it would lose them.
    fn below(home: &Path) -> Self {
        let new = home.join(".crewisle");
        let former = || FORMER.iter().map(|(folder, database)| (home.join(folder), database));
        let kept = if new.exists() { None } else { former().find(|(folder, database)| folder.join(database).exists()) };
        Self(kept.map_or(new, |(folder, _)| folder))
    }

    fn database(&self) -> PathBuf {
        let former = FORMER.iter().map(|(_, database)| self.0.join(database)).find(|path| path.exists());
        former.unwrap_or_else(|| self.0.join("crewisle.db"))
    }

    /// Whether a copy of the app under a former name may have this data open.
    fn is_former(&self) -> bool {
        !self.database().ends_with("crewisle.db")
    }

    fn accounts(&self) -> PathBuf {
        self.0.join("accounts")
    }

    /// Where tasks that belong to no project get their folders. The person is to find these, so they
    /// are in the home folder and not with the data, unless that was put somewhere else.
    fn tasks(&self) -> PathBuf {
        env::home_dir()
            .filter(|home| Self::below(home).0 == self.0)
            .map_or_else(|| self.0.join("tasks"), |home| home.join("Crewisle"))
    }

    fn worktrees(&self) -> PathBuf {
        self.0.join("worktrees")
    }

    fn memory(&self) -> PathBuf {
        self.0.join("memory")
    }

    fn attachments(&self) -> PathBuf {
        self.0.join("attachments")
    }

    fn snapshots(&self) -> PathBuf {
        self.0.join("snapshots")
    }

    /// Where a model is asked something that has nothing to do with any folder. It stays empty.
    fn questions(&self) -> PathBuf {
        self.0.join("questions")
    }
}

pub fn run() {
    let Some(data_dir) = DataDir::locate() else {
        fail("Your home folder could not be found.");
    };
    // Two copies of the app on one database would take each other's agents for leftovers.
    // SAFETY: this is the main thread, and the text is constant.
    if data_dir.is_former() && unsafe { crewisle_is_open(SYNVEX.as_ptr()) } {
        fail(
            "SYNVEX, as this app was called before, is still open. Both use the same data.\n\n\
             Quit it with ⌘Q, then open Crewisle again.",
        );
    }
    let database = match Database::open(&data_dir.database()) {
        Ok(database) => Arc::new(database),
        Err(error) => fail(&format!("The data in {} could not be opened.\n\n{error}", data_dir.0.display())),
    };
    let (attachments, snapshots) = (data_dir.attachments(), data_dir.snapshots());
    // After the folder was made, and before anything can go wrong unseen.
    log::start(&data_dir.0.join("crewisle.log"));

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show_main_window(app)))
        .plugin(tauri_plugin_dialog::init())
        .manage(database.clone())
        .manage(data_dir)
        .manage(SignIns::default())
        .manage(Shells::default())
        .manage(Unsaved::default())
        .manage(Monitor::default())
        .menu(menu)
        // macOS may end the process that draws the window, such as when memory runs out. The
        // agents don't live there, so the window only has to be drawn again.
        .on_web_content_process_terminate(|webview| {
            eprintln!("The window's own process ended and is started again");
            if let Err(error) = webview.reload() {
                eprintln!("The window could not be loaded again: {error}");
            }
        })
        .on_menu_event(|app, event| {
            if event.id() == QUIT {
                quit(app);
            }
        })
        .setup(move |app| {
            // Asking the login shell takes a moment, so it happens before anything needs it.
            thread::spawn(environment::variables);
            let handle = app.handle().clone();
            let notify = move |event| events::announce(&handle, event, ());
            let runtime = Runtime::new(database, attachments, snapshots, notify);
            runtime.recover()?;
            runtime.listen()?;
            app.manage(runtime);
            activity::publish(app.handle(), "app.started", "Crewisle opened", None)?;
            accounts::check_all(app.handle().clone());
            activity::start_forgetting(app.handle());
            memory::start(app.handle());
            island::start(app.handle())?;
            notices::start(app.handle())?;
            localhost::start(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                hide(window);
            }
        })
        .invoke_handler(tauri::generate_handler![
            accounts::add_account,
            accounts::cancel_sign_in,
            accounts::check_account,
            accounts::get_sign_in_line,
            accounts::list_accounts,
            accounts::list_codex_models,
            accounts::remove_account,
            accounts::rename_account,
            accounts::set_default_account,
            accounts::sign_in_account,
            accounts::sign_out_account,
            activity::list_activity,
            agents::team::answer_question,
            agents::team::get_team,
            agents::team::tell_team,
            agents::assign_task,
            agents::attach_files,
            agents::attach_pasted,
            agents::attach_terminal,
            agents::create_agent,
            agents::decide_approval,
            agents::detach_terminal,
            agents::list_agents,
            agents::list_approvals,
            agents::list_decisions,
            agents::release_files,
            agents::remove_agent,
            agents::rename_agent,
            agents::resize_terminal,
            agents::restart_agent,
            agents::set_agent_model,
            agents::set_agent_effort,
            agents::start_agent,
            agents::stop_agent,
            agents::type_files,
            agents::write_terminal,
            changes::get_agent_git,
            changes::list_changes,
            changes::list_files,
            changes::made::export_made,
            changes::made::list_made,
            changes::made::open_link,
            changes::made::open_made,
            changes::made::read_made,
            changes::made::show_made,
            changes::note_unsaved,
            changes::read_file,
            changes::save_file,
            editor::branches::compare_branch,
            editor::branches::get_line_author,
            editor::branches::list_branch_files,
            editor::branches::list_branches,
            editor::branches::list_file_history,
            editor::branches::read_branch_file,
            editor::branches::switch_branch,
            editor::commit::commit_changes,
            editor::commit::get_staging,
            editor::commit::push_commits,
            editor::commit::stage_files,
            editor::commit::undo_commit,
            editor::commit::write_commit_message,
            editor::files::make_file,
            editor::files::rename_file,
            editor::files::trash_file,
            editor::search::replace_code,
            editor::search::search_code,
            environment::get_environment,
            localhost::list_servers,
            localhost::stop_server,
            memory::add_memory,
            memory::delete_memory,
            memory::edit_memory,
            memory::export_memory,
            memory::forget_memory,
            memory::judge_memory,
            memory::list_memory,
            memory::list_memory_sessions,
            memory::preview_memory,
            memory::search_memory,
            memory::show_memory_files,
            notices::get_notice_access,
            notices::open_notice_settings,
            projects::add_project,
            projects::get_project_git,
            projects::list_projects,
            projects::make_project,
            projects::remove_project,
            projects::rename_project,
            projects::set_project_accounts,
            settings::get_settings,
            settings::update_settings,
            shell::close_shell,
            shell::detach_shell,
            shell::list_shells,
            shell::open_shell,
            shell::resize_shell,
            shell::write_shell,
        ])
        .build(tauri::generate_context!())
        .expect("the bundled Tauri configuration is valid")
        .run(|app, event| match event {
            RunEvent::Reopen { .. } => show_main_window(app),
            RunEvent::Exit => {
                app.state::<SignIns>().cancel_all();
                app.state::<Shells>().close_all();
                app.state::<Runtime>().stop_all();
                if let Err(error) = app.state::<Runtime>().attachments().clear() {
                    eprintln!("Attached files could not be deleted: {error}");
                }
                if let Err(error) = app.state::<database::Db>().settle() {
                    eprintln!("The database could not be settled: {error}");
                }
            }
            _ => {}
        });
}

/// The usual Mac menu, with a Quit that asks first when agents are running.
fn menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let line = || PredefinedMenuItem::separator(app);
    let about = AboutMetadata { version: Some(env!("CARGO_PKG_VERSION").into()), ..Default::default() };
    Menu::with_items(
        app,
        &[
            &Submenu::with_items(
                app,
                "Crewisle",
                true,
                &[
                    &PredefinedMenuItem::about(app, None, Some(about))?,
                    &line()?,
                    &PredefinedMenuItem::hide(app, None)?,
                    &PredefinedMenuItem::hide_others(app, None)?,
                    &PredefinedMenuItem::show_all(app, None)?,
                    &line()?,
                    &MenuItem::with_id(app, QUIT, "Quit Crewisle", true, Some("Cmd+Q"))?,
                ],
            )?,
            &Submenu::with_items(
                app,
                "Edit",
                true,
                &[
                    &PredefinedMenuItem::undo(app, None)?,
                    &PredefinedMenuItem::redo(app, None)?,
                    &line()?,
                    &PredefinedMenuItem::cut(app, None)?,
                    &PredefinedMenuItem::copy(app, None)?,
                    &PredefinedMenuItem::paste(app, None)?,
                    &PredefinedMenuItem::select_all(app, None)?,
                ],
            )?,
            &Submenu::with_items(
                app,
                "Window",
                true,
                &[
                    &PredefinedMenuItem::minimize(app, None)?,
                    &PredefinedMenuItem::fullscreen(app, None)?,
                    &PredefinedMenuItem::close_window(app, None)?,
                ],
            )?,
        ],
    )
}

fn quit(app: &AppHandle) {
    let running = (app.state::<Runtime>().connected_count(), app.state::<Shells>().busy_count());
    let Some(warning) = warning(running.0, running.1, app.state::<Unsaved>().count()) else {
        return app.exit(0);
    };
    let handle = app.clone();
    app.dialog()
        .message(warning)
        .title("Quit Crewisle?")
        .buttons(MessageDialogButtons::OkCancelCustom("Quit".into(), "Cancel".into()))
        .show(move |confirmed| {
            if confirmed {
                handle.exit(0);
            }
        });
}

/// What quitting would stop or lose, if anything.
fn warning(agents: usize, commands: usize, unsaved: usize) -> Option<String> {
    let are = |count: usize, what: &str| if count == 1 { format!("1 {what} is") } else { format!("{count} {what}s are") };
    let stopped = match (agents, commands) {
        (0, 0) => None,
        (0, _) => Some(format!("{} still running in a terminal and will be stopped.", are(commands, "command"))),
        (_, 0) => Some(format!(
            "{} still running and will be stopped. You can resume the conversation later.",
            are(agents, "agent")
        )),
        _ => Some(format!(
            "{} still running and will be stopped, along with what runs in a terminal. You can resume the conversation later.",
            are(agents, "agent")
        )),
    };
    let lost = match unsaved {
        0 => None,
        1 => Some("What you changed in 1 file is not saved and will be lost.".into()),
        _ => Some(format!("What you changed in {unsaved} files is not saved and will be lost.")),
    };
    let parts: Vec<String> = [lost, stopped].into_iter().flatten().collect();
    (!parts.is_empty()).then(|| parts.join("\n\n"))
}

/// Closing the window keeps the app and its agents running; Cmd+Q quits. A full
/// screen window leaves full screen first, because hiding it there strands an empty Space.
fn hide(window: &Window) {
    let result = match window.is_fullscreen() {
        Ok(true) => window.set_fullscreen(false),
        _ => window.hide(),
    };
    if let Err(error) = result {
        eprintln!("Could not close the window: {error}");
    }
}

fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn fail(message: &str) -> ! {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("Crewisle can't start")
        .set_description(message)
        .show();
    std::process::exit(1)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{warning, DataDir};

    #[test]
    fn quitting_asks_only_when_something_would_be_stopped_or_lost() {
        assert_eq!(warning(0, 0, 0), None);
        assert!(warning(1, 0, 0).unwrap().starts_with("1 agent is still running and"));
        assert!(warning(0, 2, 0).unwrap().starts_with("2 commands are still running in a terminal"));
        assert!(warning(3, 1, 0).unwrap().contains("along with"));
        assert_eq!(warning(0, 0, 1).unwrap(), "What you changed in 1 file is not saved and will be lost.");
        let both = warning(1, 0, 2).unwrap();
        assert!(both.starts_with("What you changed in 2 files") && both.contains("1 agent is"));
    }

    #[test]
    fn tasks_without_a_project_are_where_the_person_finds_them() {
        let home = std::env::home_dir().unwrap();
        assert_eq!(DataDir::below(&home).tasks(), home.join("Crewisle"));
        assert_eq!(DataDir("/elsewhere".into()).tasks(), std::path::Path::new("/elsewhere/tasks"));
    }

    #[test]
    fn data_from_before_the_new_name_stays_in_use() {
        let home = tempfile::tempdir().unwrap();
        let at = |path: &str| home.path().join(path);
        let used = || DataDir::below(home.path());
        assert_eq!(used().database(), at(".crewisle/crewisle.db"));
        assert!(!used().is_former());

        fs::create_dir(at(".clawdesk")).unwrap();
        assert_eq!(used().0, at(".crewisle"), "an empty folder holds nothing");
        fs::write(at(".clawdesk/clawdesk.db"), "").unwrap();
        assert_eq!(used().database(), at(".clawdesk/clawdesk.db"));
        assert!(used().is_former());

        fs::create_dir(at(".synvex")).unwrap();
        fs::write(at(".synvex/synvex.db"), "").unwrap();
        assert_eq!(used().database(), at(".synvex/synvex.db"), "the later name has the later data");

        fs::create_dir(at(".crewisle")).unwrap();
        assert_eq!(used().database(), at(".crewisle/crewisle.db"));
    }
}
