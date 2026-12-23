//! FluffyFrame: unofficial Warframe companion, a Rust port of WFHelper.
//!
//! Original: `main.ts` (Electron bootstrap). Layout mirrors the original repo:
//! - `src/` here     ≈ original `src/` (views, components, stores) + `main.ts`
//! - `src/ipc/`      ≈ original `ipc/` + the Electron main process (worker threads)
//! - `crates/fluffyframe-core` ≈ original `config/` + `services/`
//! - `wf_api`        = FluffyPunk's wf-api-rust (git dependency) as a library (inventory from the game)

// Release builds on Windows run as a GUI app: no console window alongside it.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod app_nap;
mod arbi_overlay;
mod assets;
mod components;
mod console;
mod core_text;
mod eidolon_overlay;
#[cfg(any(windows, target_os = "linux"))]
mod graphics;
mod hotkey;
mod i18n;
mod image_loader;
mod ipc;
mod memory;
mod pt_overlay;
mod relic_overlay;
mod riven_overlay;
mod single_instance;
mod stores;
mod theme;
mod theme_presets;
mod tray;
mod views;

use fluffyframe_core::config::app_meta;

fn main() -> eframe::Result<()> {
    ipc::limit_ocr_threads();
    console::attach_parent();
    memory::limit_arenas();
    app_nap::disable();
    // Held until main returns. Taken before the logger, which may rotate the
    // running instance's log file.
    let instance = single_instance::claim();
    if let Ok(None) = instance {
        single_instance::show_running();
        return Ok(());
    }
    fluffyframe_core::services::logger::init();
    log::info!("starting FluffyFrame {}", app_meta::APP_VERSION);
    if let Err(e) = &instance {
        // A folder that can't be locked (some network shares) shouldn't keep the app from starting.
        log::warn!("can't check for another instance: {e}");
    }

    let mut viewport = egui::ViewportBuilder::default();
    match eframe::icon_data::from_png_bytes(assets::APP_ICON) {
        Ok(icon) => viewport = viewport.with_icon(icon),
        Err(e) => log::warn!("app icon: {e}"),
    }
    let mut options = eframe::NativeOptions {
        viewport: viewport
            .with_title(app_meta::APP_NAME)
            // The desktop entry's name: Wayland docks find the app's name and
            // icon by it.
            .with_app_id(app_meta::PORTAL_APP_ID)
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([900.0, 560.0])
            // Frameless: the title bar is drawn by the app (status_bar::title_strip).
            .with_decorations(false),
        ..Default::default()
    };
    // The app outlives its window: one closed to the background (app::CLOSE_TO_BACKGROUND) is made
    // again when the tray asks, while the app goes on without it.
    let mut app = None;
    let result = loop {
        #[cfg(any(windows, target_os = "linux"))]
        let result = graphics::run(&mut options, &mut app);
        #[cfg(not(any(windows, target_os = "linux")))]
        let result = run_gui(options.clone(), &mut app, || {});

        let Some(running) = app.as_mut() else { break result };
        let Some((size, maximized)) = running.closed_to_background else { break result };
        if result.is_err() || !running.run_in_background() {
            break result;
        }
        options.viewport = options.viewport.clone().with_inner_size(size).with_maximized(maximized);
    };
    if let Some(app) = &app {
        app.on_exit();
    }
    result
}

/// Opens a window on `app`, creating the app with the first one.
fn run_gui(options: eframe::NativeOptions, app: &mut Option<app::FluffyFrameApp>, on_start: impl FnOnce()) -> eframe::Result<()> {
    eframe::run_native(
        app_meta::APP_NAME,
        options,
        Box::new(|cc| {
            on_start();
            let app = match app {
                Some(app) => {
                    app.attach(&cc.egui_ctx);
                    app
                }
                None => app.insert(app::FluffyFrameApp::new(&cc.egui_ctx)),
            };
            Ok(Box::new(app::Window(app)))
        }),
    )
}
