//! The window's menus (File, Edit, View, Workflow, Agents, Help) and their shortcuts.
//! Quit is handled here; every other item is sent to the window as a `menu-action` event
//! carrying the item's id, and the screens run the same action as the command palette
//! (`ui/src/lib/create/actions.ts` lists the ids).

use tauri::menu::{Menu, MenuEvent, MenuItemBuilder, SubmenuBuilder};
use tauri::{App, AppHandle, Emitter, Runtime};

const QUIT: &str = "quit";

/// (id, label, shortcut) for each item the screens handle, grouped by menu.
const FILE: [(&str, &str, Option<&str>); 3] = [
    ("new-project", "New Project…", Some("CmdOrCtrl+N")),
    ("open-project", "Open Project…", Some("CmdOrCtrl+O")),
    ("settings", "Settings…", Some("CmdOrCtrl+,")),
];
/// The text size items carry no accelerator: Ctrl+= / Ctrl+- / Ctrl+0 are handled by the
/// page itself, and a menu accelerator as well would change the size twice per press.
const VIEW: [(&str, &str, Option<&str>); 5] = [
    ("command-palette", "Command Palette…", Some("CmdOrCtrl+K")),
    ("appearance", "Appearance…", None),
    ("text-larger", "Larger Text (Ctrl+=)", None),
    ("text-smaller", "Smaller Text (Ctrl+-)", None),
    ("text-reset", "Reset Text Size (Ctrl+0)", None),
];
const WORKFLOW: [(&str, &str, Option<&str>); 3] = [
    (
        "new-plan",
        "New Plan from Prompt",
        Some("CmdOrCtrl+Shift+P"),
    ),
    ("decision-log", "Open Decision Log", None),
    ("abandon-workflow", "Abandon Workflow…", None),
];
const AGENTS: [(&str, &str, Option<&str>); 2] = [
    ("resume-all", "Resume All Agents", None),
    ("stop-all", "Stop All Agents…", None),
];
const HELP: [(&str, &str, Option<&str>); 1] = [("about", "About rlab", None)];

pub fn install(app: &mut App) -> tauri::Result<()> {
    let menu = build(app.handle())?;
    app.set_menu(menu)?;
    app.on_menu_event(on_menu_event);
    Ok(())
}

fn build<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    let quit = MenuItemBuilder::with_id(QUIT, "Quit")
        .accelerator("CmdOrCtrl+Q")
        .build(app)?;
    let file = with_items(SubmenuBuilder::new(app, "File"), app, &FILE)?
        .separator()
        .item(&quit)
        .build()?;
    let edit = SubmenuBuilder::new(app, "Edit")
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .separator()
        .select_all()
        .build()?;
    let view = with_items(SubmenuBuilder::new(app, "View"), app, &VIEW)?.build()?;
    let workflow = with_items(SubmenuBuilder::new(app, "Workflow"), app, &WORKFLOW)?.build()?;
    let agents = with_items(SubmenuBuilder::new(app, "Agents"), app, &AGENTS)?.build()?;
    let help = with_items(SubmenuBuilder::new(app, "Help"), app, &HELP)?.build()?;
    Menu::with_items(app, &[&file, &edit, &view, &workflow, &agents, &help])
}

fn with_items<'m, R: Runtime>(
    mut submenu: SubmenuBuilder<'m, R, AppHandle<R>>,
    app: &AppHandle<R>,
    items: &[(&str, &str, Option<&str>)],
) -> tauri::Result<SubmenuBuilder<'m, R, AppHandle<R>>> {
    for &(id, label, shortcut) in items {
        let mut item = MenuItemBuilder::with_id(id, label);
        if let Some(shortcut) = shortcut {
            item = item.accelerator(shortcut);
        }
        submenu = submenu.item(&item.build(app)?);
    }
    Ok(submenu)
}

fn on_menu_event<R: Runtime>(app: &AppHandle<R>, event: MenuEvent) {
    let id = event.id().as_ref();
    if id == QUIT {
        app.exit(0);
        return;
    }
    if let Err(err) = app.emit("menu-action", id) {
        eprintln!("rlab: could not pass the menu choice to the window: {err}");
    }
}
