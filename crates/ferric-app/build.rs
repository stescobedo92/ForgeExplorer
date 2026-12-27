//! Compile the native icon only on a Windows SDK host. Never search the
//! checkout or invoke a shell to locate or run the resource compiler.
use std::{env, error::Error};

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS")? != "windows" {
        return Ok(());
    }
    #[cfg(windows)]
    {
        windows_icon()
    }
    #[cfg(not(windows))]
    Err("The Windows build needs a Windows SDK host".into())
}

#[cfg(windows)]
fn windows_icon() -> Result<(), Box<dyn Error>> {
    use std::{path::PathBuf, process::Command};

    println!("cargo::rerun-if-changed=icon.rc");
    println!("cargo::rerun-if-changed=../../assets/icons/app-icon.ico");
    let sdk = find_msvc_tools::find_windows_sdk(env::consts::ARCH)
        .ok_or("Install the Windows SDK with the MSVC build tools")?;
    let compiler = sdk
        .path()
        .map(|dir| dir.join("rc.exe"))
        .find(|path| path.is_absolute() && path.is_file())
        .ok_or("The Windows SDK resource compiler is missing")?;
    let resource = PathBuf::from(env::var_os("OUT_DIR").ok_or("No Cargo output directory")?)
        .join("ferric-icon.res");
    let result = Command::new(compiler)
        .args(["/nologo", "/x", "/fo"])
        .arg(&resource)
        .arg("icon.rc")
        .status()?;
    if !result.success() {
        return Err("Failed to compile the Ferric Files icon".into());
    }
    println!(
        "cargo::rustc-link-arg-bin=ferric-app={}",
        resource.display()
    );
    Ok(())
}
