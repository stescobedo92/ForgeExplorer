//! Translate the reviewed WGSL into Shader Model 5.0 bytecode at build time.
//! No compiler, shader source or runtime filesystem search is needed by the app.

use naga::{
    ResourceBinding, ShaderStage,
    back::hlsl,
    valid::{Capabilities, ValidationFlags, Validator},
};
use std::{
    env,
    error::Error,
    fs, io,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    process::Command,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const SHADERS: &str = "../../vendor/warpui/src/rendering/wgpu/shaders";
const KITS: &str = r"C:\Program Files (x86)\Windows Kits\10\bin";
const REPARSE_POINT: u32 = 0x400;

// Use a fixed, administrator-installed SDK location. Never resolve FXC through
// PATH, the workspace, the output directory or a toolchain override.
fn regular(path: &Path, directory: bool) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| {
        meta.file_attributes() & REPARSE_POINT == 0
            && if directory {
                meta.is_dir()
            } else {
                meta.is_file()
            }
    })
}

fn sdk_version(name: &str) -> Option<[u32; 4]> {
    let mut fields = name.split('.');
    let mut version = [0; 4];
    for part in &mut version {
        let field = fields.next()?;
        if !field.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *part = field.parse().ok()?;
    }
    (version[0] == 10 && fields.next().is_none()).then_some(version)
}

fn compiler() -> Result<PathBuf> {
    let root = Path::new(KITS);
    if !root.ancestors().all(|path| regular(path, true)) {
        return Err("A standard Windows 10 or 11 SDK installation is required".into());
    }
    let arch = match env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        "x86" => "x86",
        _ => return Err("Unsupported Windows SDK host architecture".into()),
    };
    let mut candidates = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let Some(version) = entry.file_name().to_str().and_then(sdk_version) else {
            continue;
        };
        let bin = entry.path().join(arch);
        let fxc = bin.join("fxc.exe");
        if regular(&entry.path(), true)
            && regular(&bin, true)
            && regular(&fxc, false)
            && regular(&bin.join("d3dcompiler_47.dll"), false)
        {
            candidates.push((version, fxc));
        }
    }
    candidates
        .into_iter()
        .max()
        .map(|(_, path)| path)
        .ok_or_else(|| {
            "The Windows SDK must include the host FXC compiler and D3DCompiler 47".into()
        })
}

fn options() -> hlsl::Options {
    // b0, t0 and s0 use independent register classes in D3D11.
    hlsl::Options {
        shader_model: hlsl::ShaderModel::V5_0,
        fake_missing_bindings: false,
        binding_map: [(0, 0), (1, 0), (1, 1)]
            .into_iter()
            .map(|(group, binding)| {
                (
                    ResourceBinding { group, binding },
                    hlsl::BindTarget::default(),
                )
            })
            .collect(),
        sampler_buffer_binding_map: [(
            hlsl::SamplerIndexBufferKey { group: 1 },
            hlsl::BindTarget {
                register: 1,
                ..Default::default()
            },
        )]
        .into_iter()
        .collect(),
        ..Default::default()
    }
}

fn translate(source: &str, fragment: &str, sampler: Option<&str>) -> Result<String> {
    let module = naga::front::wgsl::parse_str(source)?;
    let info = Validator::new(ValidationFlags::all(), Capabilities::empty()).validate(&module)?;
    let mut output = String::new();
    let reflection = hlsl::Writer::new(&mut output, &options(), &Default::default())
        .write(&module, &info, None)?;
    let expected = [
        (ShaderStage::Vertex, "vs_main"),
        (ShaderStage::Fragment, fragment),
    ];
    if module.entry_points.len() != expected.len()
        || reflection.entry_point_names.len() != expected.len()
        || module
            .entry_points
            .iter()
            .zip(&reflection.entry_point_names)
            .zip(expected)
            .any(|((ep, emitted), (stage, name))| {
                ep.stage != stage || ep.name != name || emitted.as_deref().ok() != Some(name)
            })
    {
        return Err("Unexpected WarpUI shader entry points".into());
    }

    if let Some(name) = sampler {
        // Naga 30 emits SM5.1 sampler heaps even in SM5.0 mode. Each pinned
        // textured shader uses exactly one ordinary sampler at a constant index.
        // Replace only that complete declaration block, never any shader math.
        let heap = format!(
            "SamplerState nagaSamplerHeap[2048]: register(s0, space0);\n\
             SamplerComparisonState nagaComparisonSamplerHeap[2048]: register(s0, space1);\n\
             StructuredBuffer<uint> nagaGroup1SamplerIndexArray : register(t1, space0);\n\
             static const SamplerState {name} = nagaSamplerHeap[nagaGroup1SamplerIndexArray[0]];"
        );
        if output.matches(&heap).count() != 1 {
            return Err("Unexpected Naga sampler layout for Shader Model 5.0".into());
        }
        output = output.replacen(&heap, &format!("SamplerState {name} : register(s0);"), 1);
    }
    let textured = usize::from(sampler.is_some());
    if output.matches("register(").count() != 1 + 2 * textured
        || output.matches("register(b0)").count() != 1
        || output.matches("register(t0)").count() != textured
        || output.matches("register(s0)").count() != textured
    {
        return Err("Unexpected D3D11 resource registers".into());
    }
    Ok(output)
}

fn run_fxc(fxc: &Path, source: &Path, stage: &str, entry: &str, blob: &Path) -> Result<()> {
    let bin = fxc.parent().ok_or("Missing SDK directory")?;
    let output = Command::new(fxc)
        .current_dir(bin)
        .env_clear()
        .args(["/nologo", "/Ges", "/WX", "/O3", "/Qstrip_debug", "/T"])
        .arg(format!("{stage}_5_0"))
        .args(["/E", entry, "/Fo"])
        .arg(blob)
        .arg(source)
        .output()?;
    if !output.status.success() {
        return Err(format!("FXC failed for {entry} ({stage}_5_0), {}", output.status).into());
    }
    let bytes = fs::read(blob)?;
    if !bytes.starts_with(b"DXBC")
        || bytes.get(24..28) != Some(&u32::try_from(bytes.len())?.to_le_bytes())
    {
        return Err("FXC returned an invalid DXBC container".into());
    }
    Ok(())
}

pub(super) fn compile() -> Result<()> {
    let fxc = compiler()?;
    println!("cargo::rerun-if-changed={}", fxc.display());
    println!(
        "cargo::rerun-if-changed={}",
        fxc.with_file_name("d3dcompiler_47.dll").display()
    );
    let out = PathBuf::from(env::var_os("OUT_DIR").ok_or("Missing Cargo output directory")?);
    if !out.is_absolute() {
        return Err("Expected an absolute Cargo output directory".into());
    }
    let staging = out.join(format!("shaders-{}", std::process::id()));
    fs::create_dir(&staging)?;
    build_all(&fxc, &out, &staging)?;
    fs::remove_dir(staging)?;
    Ok(())
}

fn build_all(fxc: &Path, out: &Path, staging: &Path) -> Result<()> {
    let mut blobs = Vec::new();
    for (kind, fragment, sampler) in [
        ("rect", "rect_fs_main", None),
        ("glyph", "fs_main", Some("glyphAtlasSampler")),
        ("image", "fs_main", Some("imageSampler")),
    ] {
        let file = format!("{SHADERS}/{kind}_shader.wgsl");
        println!("cargo::rerun-if-changed={file}");
        let hlsl = translate(&fs::read_to_string(&file)?, fragment, sampler).map_err(|error| {
            io::Error::other(format!("{kind} shader translation failed: {error}"))
        })?;
        let source = staging.join(format!("{kind}.hlsl"));
        fs::write(&source, hlsl)?;
        for (stage, entry) in [("vs", "vs_main"), ("ps", fragment)] {
            let blob = format!("{kind}.{stage}.cso");
            run_fxc(fxc, &source, stage, entry, &staging.join(&blob))?;
            blobs.push(blob);
        }
        fs::remove_file(source)?;
    }
    for name in blobs {
        fs::rename(staging.join(&name), out.join(&name))?;
    }
    Ok(())
}
