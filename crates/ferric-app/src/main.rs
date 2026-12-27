//! Native application bootstrap.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::io::Write;
use warpui::platform::{AppBuilder, AppCallbacks, TerminationMode, app::TerminationResult};

fn callbacks() -> AppCallbacks {
    AppCallbacks {
        // WarpUI notifies the application after removing the closed window.
        // Keep the event loop alive only while another window still needs it.
        on_window_will_close: Some(Box::new(|_, app| {
            if app.window_ids().next().is_none() {
                app.terminate_app(TerminationMode::Cancellable, None);
            }
        })),
        ..Default::default()
    }
}

fn main() -> TerminationResult {
    AppBuilder::new(callbacks(), Box::new(()), None).run(|app| {
        if let Err(error) = ferric_ui::open(app) {
            // The native winit loop exits with success on normal termination.
            // Fail before acquiring a window, workers, or persistent state.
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
}
