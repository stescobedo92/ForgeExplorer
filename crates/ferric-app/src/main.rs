//! Native application bootstrap.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use ferric_settings::Theme;
use std::io::Write;
use warpui::platform::{AppBuilder, AppCallbacks, TerminationMode, app::TerminationResult};

fn callbacks() -> AppCallbacks {
    AppCallbacks {
        // Recalculate logical breakpoints when the native client size changes.
        on_window_resized: Some(Box::new(|app| app.invalidate_all_views())),
        on_screen_changed: Some(Box::new(|app| app.invalidate_all_views())),
        on_os_appearance_changed: Some(Box::new(ferric_ui::appearance_changed)),
        on_window_will_close: Some(Box::new(|_, app| {
            if app.window_ids().next().is_none() {
                app.terminate_app(TerminationMode::Cancellable, None);
            }
        })),
        ..Default::default()
    }
}

fn main() -> TerminationResult {
    let Some(theme) = Theme::from_options(std::env::args_os().skip(1)) else {
        let _ = writeln!(std::io::stderr(), "{}", ferric_ui::USAGE);
        std::process::exit(2);
    };
    #[cfg(target_os = "linux")]
    if let Some(code) = warpui::rendering::wgpu::register_x11_probe() {
        std::process::exit(code);
    }
    let builder = AppBuilder::new(callbacks(), Box::new(ferric_ui::Art), None);
    #[cfg(target_os = "linux")]
    let builder = {
        use warpui::platform::linux::AppBuilderExt;
        let mut builder = builder;
        builder.set_window_class("ferric-files".into());
        builder
    };
    builder.run(move |app| {
        let reader: ferric_core::Reader = ferric_fs::list;
        if let Err(error) = ferric_ui::open(app, theme, reader, ferric_fs::directory_stamp) {
            // AppBuilder may have begun probing the driver before the font check.
            #[cfg(any(windows, target_os = "linux"))]
            warpui::rendering::wgpu::finish_initialization();
            let _ = writeln!(std::io::stderr(), "{error}");
            std::process::exit(1);
        }
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn native_close_events_have_an_application_handler() {
        assert!(super::callbacks().on_window_will_close.is_some());
    }

    #[test]
    fn appearance_display_and_resize_changes_are_observed() {
        let hooks = super::callbacks();
        assert!(hooks.on_os_appearance_changed.is_some());
        assert!(hooks.on_window_resized.is_some());
        assert!(hooks.on_screen_changed.is_some());
    }
}
