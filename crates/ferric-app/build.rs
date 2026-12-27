//! Compile the native icon only on a Windows SDK host. Never search the
//! checkout or invoke a shell to locate or run the resource compiler.
use std::{env, error::Error};

#[cfg(windows)]
#[path = "build/icon.rs"]
mod icon;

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

    // All implicit imports including the graphics libraries are system DLLs.
    // Keep executable-relative and working directories out of their resolution.
    if env::var("CARGO_CFG_TARGET_ENV")? == "msvc" {
        println!("cargo::rustc-link-arg-bin=ferric-app=/DEPENDENTLOADFLAG:0x800");
    }
    println!("cargo::rerun-if-changed=icon.rc");
    println!("cargo::rerun-if-changed=build/icon.rs");
    println!("cargo::rerun-if-changed=../../assets/icons/png");
    let sdk = find_msvc_tools::find_windows_sdk(env::consts::ARCH)
        .ok_or("Install the Windows SDK with the MSVC build tools")?;
    let compiler = sdk
        .path()
        .map(|dir| dir.join("rc.exe"))
        .find(|path| path.is_absolute() && path.is_file())
        .ok_or("The Windows SDK resource compiler is missing")?;
    let out = PathBuf::from(env::var_os("OUT_DIR").ok_or("No Cargo output directory")?);
    let resource = out.join("ferric-icon.res");
    std::fs::write(out.join("app-icon.ico"), icon::resource()?)?;
    std::fs::write(out.join("icon.rc"), include_bytes!("icon.rc"))?;
    let result = Command::new(compiler)
        .current_dir(&out)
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
