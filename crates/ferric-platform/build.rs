//! Compile the vendored WarpUI shader sources only for a Windows target.

#[cfg(windows)]
#[path = "build/shaders.rs"]
mod shaders;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::var("CARGO_CFG_TARGET_OS")? != "windows" {
        return Ok(());
    }

    #[cfg(windows)]
    return shaders::compile();

    #[cfg(not(windows))]
    Err("Building the Windows renderer requires the Windows SDK on a Windows host".into())
}
