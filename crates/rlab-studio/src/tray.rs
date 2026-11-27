use std::thread;

use async_channel::Sender;
use tray_icon::{
    Icon, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem},
};

/// The rlab logo as raw 32x32 RGBA, rendered by `scripts/render-icons.sh`.
const ICON_RGBA: &[u8] = include_bytes!("../../../assets/brand/rlab-32.rgba");
const ICON_SIZE: u32 = 32;

#[derive(Clone, Copy)]
pub enum TrayAction {
    Show,
    Quit,
}

/// Whether the desktop shows tray icons. On Linux that needs a StatusNotifier host;
/// stock GNOME has none until the AppIndicator extension is enabled.
#[cfg(target_os = "linux")]
pub fn host_available() -> bool {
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
pub fn host_available() -> bool {
    true
}

pub fn create(actions: Sender<TrayAction>) -> Result<TrayIcon, String> {
    let show = MenuItem::with_id("show-rlab", "Show rlab", true, None);
    let quit = MenuItem::with_id("quit-rlab", "Quit", true, None);
    let menu = Menu::with_items(&[&show, &quit]).map_err(|error| error.to_string())?;
    let icon = Icon::from_rgba(ICON_RGBA.to_vec(), ICON_SIZE, ICON_SIZE)
        .map_err(|error| error.to_string())?;
    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_icon(icon)
        .with_tooltip("rlab")
        .build()
        .map_err(|error| error.to_string())?;

    let show_id = show.id().clone();
    let quit_id = quit.id().clone();
    let menu_actions = actions.clone();
    thread::Builder::new()
        .name("rlab-tray-menu".into())
        .spawn(move || {
            while let Ok(event) = MenuEvent::receiver().recv() {
                let action = if event.id == show_id {
                    Some(TrayAction::Show)
                } else if event.id == quit_id {
                    Some(TrayAction::Quit)
                } else {
                    None
                };
                if let Some(action) = action
                    && menu_actions.send_blocking(action).is_err()
                {
                    break;
                }
            }
        })
        .map_err(|error| format!("Could not start tray menu handling: {error}"))?;

    let icon_actions = actions.clone();
    thread::Builder::new()
        .name("rlab-tray-icon".into())
        .spawn(move || {
            while let Ok(event) = TrayIconEvent::receiver().recv() {
                if matches!(
                    event,
                    TrayIconEvent::Click {
                        button: tray_icon::MouseButton::Left,
                        ..
                    }
                ) && icon_actions.send_blocking(TrayAction::Show).is_err()
                {
                    break;
                }
            }
        })
        .map_err(|error| format!("Could not start tray icon handling: {error}"))?;

    Ok(tray)
}
