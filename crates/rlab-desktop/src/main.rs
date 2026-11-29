//! Assay's desktop app: a Tauri window over the same workspace the CLI and the agents use.
//! The workspace lives on its own thread ([`engine`]); screens call typed commands
//! ([`commands`]) and refresh when the engine says something changed.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod engine;
mod menu;
mod startup;
mod tray;

use tauri::Manager;

fn main() {
    if std::env::args().any(|arg| arg == "--version") {
        println!("rlab-desktop {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    startup::extend_path();
    let root = startup::project_root();
    let builder = commands::builder();
    // Development builds keep the screens' TypeScript bindings in step with the commands.
    #[cfg(debug_assertions)]
    if let Err(err) = commands::export_bindings(&builder, commands::BINDINGS_PATH) {
        eprintln!("rlab: could not write the TypeScript bindings: {err}");
    }
    let invoke_handler = builder.invoke_handler();
    let built = tauri::Builder::default()
        // First, so a second launch hands over before anything else starts.
        .plugin(tauri_plugin_single_instance::init(|app, argv, cwd| {
            tray::second_launch(app, argv, cwd);
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(invoke_handler)
        .on_window_event(tray::on_window_event)
        .setup(move |app| {
            builder.mount_events(app);
            menu::install(app)?;
            tray::install(app);
            let handle = app.handle().clone();
            app.manage(engine::Engine::start(root, engine::emit_to(handle)));
            app.manage(commands::updates::start(app.handle()));
            Ok(())
        })
        .build(tauri::generate_context!());
    let app = match built {
        Ok(app) => app,
        Err(err) => {
            eprintln!("rlab: {err}");
            std::process::exit(1);
        }
    };
    app.run(|app, event| {
        // Every way of quitting (menu, tray, the window without a tray) ends here.
        if let tauri::RunEvent::Exit = event {
            commands::updates::on_exit(app);
        }
    });
}
