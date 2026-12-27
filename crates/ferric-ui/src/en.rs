pub const TITLE: &str = "Ferric Files";
pub const WORDMARK: &str = "F E R R I C    F I L E S";
pub const GREETING: &str = "Hello, world.";
pub const NO_FONT: &str =
    "Ferric Files could not load a system font. Install Noto Sans and restart.";

#[cfg(not(target_os = "macos"))]
pub const EXIT_HINT: &str = "Press Alt + F4 to close";

#[cfg(target_os = "macos")]
pub const EXIT_HINT: &str = "Quit from the Dock";
