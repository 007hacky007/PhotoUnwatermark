//! Prints where each model runs and checks one segmenter pass.
//!
//! `cargo run --release --example device_report -- [--cpu] [--helper <dir>] [--expect-dml <dir|none>] [<models dir>]`
//! `--expect-dml` loads the segmenter only and exits 1 unless the loaded DirectML.dll is in that
//! folder (`none`: not loaded).
//! The models dir defaults to `PUW_MODELS_DIR`.

use std::path::PathBuf;
use std::time::Instant;

use puw_core::engine::{Engine, EngineOptions, ModelKind, ModelPaths};

fn main() {
    puw_core::harden_dll_search();
    let mut prefer_gpu = true;
    let mut helper: Option<PathBuf> = None;
    let mut expect_dml: Option<String> = None;
    let mut models = std::env::var_os("PUW_MODELS_DIR").map(PathBuf::from);
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--cpu") => prefer_gpu = false,
            Some("--helper") => helper = args.next().map(PathBuf::from),
            Some("--expect-dml") => expect_dml = args.next().map(|a| a.to_string_lossy().into()),
            _ => models = Some(PathBuf::from(arg)),
        }
    }
    let Some(models) = models else {
        eprintln!(
            "usage: device_report [--cpu] [--helper <dir>] [--expect-dml <dir|none>] <models dir>"
        );
        std::process::exit(2);
    };

    let paths = ModelPaths::from_dir(&models).unwrap_or_else(|e| fail(e));
    let engine = Engine::new(
        &paths,
        EngineOptions {
            prefer_gpu,
            gpu_helper_dir: helper,
            // Without a cache folder, Core ML leaves a new temp folder on every load.
            cache_dir: Some(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../target/test-model-cache/puw-example"),
            ),
            ..EngineOptions::default()
        },
    )
    .unwrap_or_else(|e| fail(e));
    if let Some(expect) = expect_dml {
        engine
            .load(ModelKind::Segmenter)
            .unwrap_or_else(|e| fail(e));
        let loaded = loaded_directml();
        let ok = match (&loaded, expect.as_str()) {
            (None, "none") => true,
            (Some(path), dir) if dir != "none" => {
                let want = std::path::absolute(dir).unwrap_or_else(|_| dir.into());
                path.parent().is_some_and(|p| {
                    p.to_string_lossy()
                        .eq_ignore_ascii_case(&want.to_string_lossy())
                })
            }
            _ => false,
        };
        if !ok {
            eprintln!("unexpected DirectML.dll: expected {expect}, got {loaded:?}");
            std::process::exit(1);
        }
        return;
    }
    for kind in [ModelKind::Segmenter, ModelKind::Lama, ModelKind::Face] {
        let start = Instant::now();
        let backend = engine.load(kind).unwrap_or_else(|e| fail(e));
        let name = format!("{kind:?}:").to_lowercase();
        println!("{name:<10} {backend:?} (loaded in {:.1?})", start.elapsed());
    }

    let start = Instant::now();
    let prob = engine
        .run_segmenter(&vec![0.0; 3 * 512 * 512])
        .unwrap_or_else(|e| fail(e));
    println!(
        "segmenter pass: {} values in {:.1?}",
        prob.len(),
        start.elapsed()
    );
    loaded_directml();
}

fn fail(err: puw_core::Error) -> ! {
    eprintln!("error: {err}");
    std::process::exit(1);
}

/// Prints which DirectML.dll the process has loaded, if any, and returns its path.
#[cfg(windows)]
fn loaded_directml() -> Option<PathBuf> {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
        fn GetModuleFileNameW(module: *mut c_void, buf: *mut u16, len: u32) -> u32;
    }
    let name: Vec<u16> = "DirectML.dll".encode_utf16().chain(Some(0)).collect();
    // SAFETY: NUL-terminated name; the buffer length matches the buffer.
    let module = unsafe { GetModuleHandleW(name.as_ptr()) };
    if module.is_null() {
        println!("DirectML.dll: not loaded");
        return None;
    }
    let mut buf = [0u16; 1024];
    let len = unsafe { GetModuleFileNameW(module, buf.as_mut_ptr(), buf.len() as u32) };
    let path = PathBuf::from(String::from_utf16_lossy(&buf[..len as usize]));
    println!("DirectML.dll: loaded from {}", path.display());
    Some(path)
}

#[cfg(not(windows))]
fn loaded_directml() -> Option<PathBuf> {
    None
}
