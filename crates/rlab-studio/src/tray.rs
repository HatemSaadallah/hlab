use std::thread;

use async_channel::Sender;
use tray_icon::{
    Icon, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem},
};

#[derive(Clone, Copy)]
pub enum TrayAction {
    Show,
    Quit,
}

pub fn create(actions: Sender<TrayAction>) -> Result<TrayIcon, String> {
    let show = MenuItem::with_id("show-rlab", "Show rlab", true, None);
    let quit = MenuItem::with_id("quit-rlab", "Quit", true, None);
    let menu = Menu::with_items(&[&show, &quit]).map_err(|error| error.to_string())?;
    let icon = Icon::from_rgba(icon_pixels(), 16, 16).map_err(|error| error.to_string())?;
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
                if let Some(action) = action {
                    if menu_actions.send_blocking(action).is_err() {
                        break;
                    }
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
                ) {
                    if icon_actions.send_blocking(TrayAction::Show).is_err() {
                        break;
                    }
                }
            }
        })
        .map_err(|error| format!("Could not start tray icon handling: {error}"))?;

    Ok(tray)
}

fn icon_pixels() -> Vec<u8> {
    let mut pixels = vec![0; 16 * 16 * 4];
    for y in 2..14 {
        for x in 2..14 {
            let offset = (y * 16 + x) * 4;
            pixels[offset..offset + 4].copy_from_slice(&[62, 132, 230, 255]);
            let mark = (x == 4 && (4..12).contains(&y))
                || ((4..10).contains(&x) && matches!(y, 4 | 5 | 7 | 8))
                || (x == 9 && (5..7).contains(&y))
                || (y >= 8 && (x == y + 1 || x == y + 2));
            if mark {
                pixels[offset..offset + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
    }
    pixels
}
