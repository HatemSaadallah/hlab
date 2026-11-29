//! The tray icon (Show Assay, Quit), what the window's close button does, and a second
//! launch. With a tray, closing hides the window there and Assay keeps its agents running
//! (saying so the first time); without one, closing quits, because a hidden window would
//! have no way back. Launching Assay again shows this window instead of starting a second
//! Assay whose workspace would run the same project's agents and checks a second time.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::image::Image;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, Manager, Runtime, Window, WindowEvent};
use tauri_plugin_notification::NotificationExt;

use crate::engine::Engine;

/// The Assay logo as raw 32×32 RGBA, rendered by `scripts/render-icons.sh`.
const ICON_RGBA: &[u8] = include_bytes!("../../../assets/brand/rlab-32.rgba");
const ICON_SIZE: u32 = 32;
const SHOW: &str = "show-rlab";
const QUIT: &str = "quit-rlab";
const MAIN_WINDOW: &str = "main";

/// Whether a tray icon is showing, so closing the window should hide it there.
static IN_TRAY: AtomicBool = AtomicBool::new(false);
/// Whether the researcher was told that closing left Assay running in the tray.
static TOLD_HIDDEN: AtomicBool = AtomicBool::new(false);

/// Add the tray icon when the desktop shows one.
pub fn install(app: &App) {
    if !host_available() {
        eprintln!("rlab runs without a tray icon: this desktop shows no tray icons");
        return;
    }
    // The Linux tray loads libayatana-appindicator3 at run time and panics when it is
    // missing; that only means no tray.
    match catch_unwind(AssertUnwindSafe(|| create(app))) {
        Ok(Ok(())) => IN_TRAY.store(true, Ordering::Relaxed),
        Ok(Err(err)) => eprintln!("rlab runs without a tray icon: {err}"),
        Err(_) => eprintln!("rlab runs without a tray icon: the tray library could not be loaded"),
    }
}

fn create(app: &App) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, SHOW, "Show rlab", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, QUIT, "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &quit])?;
    TrayIconBuilder::with_id("rlab")
        .icon(Image::new(ICON_RGBA, ICON_SIZE, ICON_SIZE))
        .tooltip("rlab")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            SHOW => show_window(app),
            QUIT => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_window(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

fn show_window<R: Runtime>(app: &AppHandle<R>) {
    let Some(window) = app.get_webview_window(MAIN_WINDOW) else {
        return;
    };
    let shown = window
        .show()
        .and_then(|()| window.unminimize())
        .and_then(|()| window.set_focus());
    if let Err(err) = shown {
        eprintln!("rlab: could not show the window from the tray: {err}");
    }
}

/// With a tray, the close button hides the window instead of quitting.
pub fn on_window_event<R: Runtime>(window: &Window<R>, event: &WindowEvent) {
    let WindowEvent::CloseRequested { api, .. } = event else {
        return;
    };
    if !IN_TRAY.load(Ordering::Relaxed) {
        return;
    }
    api.prevent_close();
    if let Err(err) = window.hide() {
        eprintln!("rlab: could not hide the window: {err}");
        return;
    }
    if !TOLD_HIDDEN.swap(true, Ordering::Relaxed) {
        let told = window
            .app_handle()
            .notification()
            .builder()
            .title("Assay is still running")
            .body("Its agents keep working. Open it from the tray icon, or choose Quit there to stop.")
            .show();
        if let Err(err) = told {
            eprintln!("rlab: could not say it is still running in the tray: {err}");
        }
    }
}

/// Assay was launched again: show this window, and open the folder the launch names when
/// it is another project.
pub fn second_launch<R: Runtime>(app: &AppHandle<R>, argv: Vec<String>, cwd: String) {
    show_window(app);
    let Some(root) = launched_folder(&argv, Path::new(&cwd)) else {
        return;
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let Some(engine) = engine_once_started(&app).await else {
            eprintln!(
                "rlab: the workspace did not start, so {} was not opened",
                root.display()
            );
            return;
        };
        let current = engine.read(|workspace| workspace.root.clone()).await;
        let same = current.is_ok_and(|current| same_folder(&current, &root));
        if same {
            return;
        }
        if let Err(err) = engine.open(root) {
            eprintln!("rlab: could not open the project from the second launch: {err}");
        }
    });
}

/// The engine, waiting a few seconds for it when the second launch came while this one
/// was still starting.
async fn engine_once_started<R: Runtime>(app: &AppHandle<R>) -> Option<tauri::State<'_, Engine>> {
    for _ in 0..50 {
        if app.try_state::<Engine>().is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    app.try_state::<Engine>()
}

/// The folder a launch's arguments name (as `startup::project_root` reads them), resolved
/// against the folder it was launched from; `None` when there is none.
fn launched_folder(argv: &[String], cwd: &Path) -> Option<PathBuf> {
    let arg = argv.iter().skip(1).find(|arg| !arg.starts_with('-'))?;
    let folder = cwd.join(arg);
    folder.is_dir().then_some(folder)
}

fn same_folder(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Whether the desktop shows tray icons. On Linux that needs a StatusNotifier host;
/// stock GNOME has none until the AppIndicator extension is enabled, and creating the
/// icon there succeeds without anything appearing.
#[cfg(target_os = "linux")]
fn host_available() -> bool {
    let reply = std::process::Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.freedesktop.DBus",
            "--object-path",
            "/org/freedesktop/DBus",
            "--method",
            "org.freedesktop.DBus.NameHasOwner",
            "org.kde.StatusNotifierWatcher",
        ])
        .output();
    reply.is_ok_and(|output| String::from_utf8_lossy(&output.stdout).contains("true"))
}

/// macOS and Windows always show tray icons.
#[cfg(not(target_os = "linux"))]
fn host_available() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| arg.to_string()).collect()
    }

    #[test]
    fn a_launch_names_a_folder_relative_to_where_it_started() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("grid-cells")).unwrap();
        let named = launched_folder(&args(&["rlab-desktop", "grid-cells"]), dir.path());
        assert_eq!(named, Some(dir.path().join("grid-cells")));
        let absolute = dir.path().join("grid-cells").display().to_string();
        let named = launched_folder(&args(&["rlab-desktop", "--x", &absolute]), Path::new("/"));
        assert_eq!(named, Some(dir.path().join("grid-cells")));
    }

    #[test]
    fn a_launch_without_a_folder_only_shows_the_window() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(launched_folder(&args(&["rlab-desktop"]), dir.path()), None);
        let missing = args(&["rlab-desktop", "no-such-folder"]);
        assert_eq!(launched_folder(&missing, dir.path()), None);
    }

    #[test]
    fn the_same_folder_by_another_path_is_the_same_project() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("p");
        std::fs::create_dir(&project).unwrap();
        assert!(same_folder(&project, &dir.path().join("p/../p")));
        assert!(!same_folder(&project, dir.path()));
    }
}
