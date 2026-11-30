//! Prints where each model runs and checks one segmenter pass.
//!
//! `cargo run --release --example device_report -- [--cpu] [--helper <dir>] [--expect-dml <dir|none|system>] [<models dir>]`
//! `--expect-dml` loads the segmenter only and exits 1 unless the loaded DirectML.dll is in that
//! folder (`none`: not loaded; `system`: load
//! `DirectML.dll` by bare name first, and it must come from System32 or not load at all).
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
            "usage: device_report [--cpu] [--helper <dir>] [--expect-dml <dir|none|system>] <models dir>"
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
        if expect == "system" {
            // What the delay-load helper does on the first DirectML call: a load by bare name.
            probe_bare_load("DirectML.dll");
        } else {
            engine
                .load(ModelKind::Segmenter)
                .unwrap_or_else(|e| fail(e));
        }
        let loaded = loaded_directml();
        if !planted_modules_from_system32() {
            std::process::exit(1);
        }
        let ok = match (&loaded, expect.as_str()) {
            (None, "none") => true,
            // Resolved to System32, or not found at all; never the exe's folder.
            (None, "system") => true,
            (Some(path), "system") => path.parent().is_some_and(|p| in_system32(p)),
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

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut std::ffi::c_void;
    fn GetModuleFileNameW(module: *mut std::ffi::c_void, buf: *mut u16, len: u32) -> u32;
    fn LoadLibraryExW(
        file: *const u16,
        reserved: *mut std::ffi::c_void,
        flags: u32,
    ) -> *mut std::ffi::c_void;
}

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// The path of the module `name` if the process has it loaded.
#[cfg(windows)]
fn module_path(name: &str) -> Option<PathBuf> {
    // SAFETY: NUL-terminated name; the buffer length matches the buffer.
    let module = unsafe { GetModuleHandleW(wide(name).as_ptr()) };
    if module.is_null() {
        return None;
    }
    let mut buf = [0u16; 1024];
    let len = unsafe { GetModuleFileNameW(module, buf.as_mut_ptr(), buf.len() as u32) };
    Some(PathBuf::from(String::from_utf16_lossy(
        &buf[..len as usize],
    )))
}

/// Whether `dir` is the System32 folder (Windows reports it as `SYSTEM32`, so the case is ignored).
#[cfg(windows)]
fn in_system32(dir: &std::path::Path) -> bool {
    std::env::var_os("SystemRoot").is_some_and(|r| {
        let want = PathBuf::from(r).join("System32");
        dir.to_string_lossy()
            .eq_ignore_ascii_case(&want.to_string_lossy())
    })
}

/// Loads `name` by bare name with default flags, as the delay-load helper does.
#[cfg(windows)]
fn probe_bare_load(name: &str) {
    // SAFETY: NUL-terminated name; the handle is kept for the process lifetime.
    let module = unsafe { LoadLibraryExW(wide(name).as_ptr(), std::ptr::null_mut(), 0) };
    if module.is_null() {
        println!(
            "{name}: bare load failed: {}",
            std::io::Error::last_os_error()
        );
    }
}

/// Plants named like system DLLs the exe may import must not be the ones loaded.
#[cfg(windows)]
fn planted_modules_from_system32() -> bool {
    let mut ok = true;
    for name in ["version.dll", "dbghelp.dll"] {
        let Some(path) = module_path(name) else {
            println!("{name}: not loaded");
            continue;
        };
        println!("{name}: loaded from {}", path.display());
        if !path.parent().is_some_and(in_system32) {
            eprintln!("{name} did not come from System32");
            ok = false;
        }
    }
    ok
}

/// Prints which DirectML.dll the process has loaded, if any, and returns its path.
#[cfg(windows)]
fn loaded_directml() -> Option<PathBuf> {
    match module_path("DirectML.dll") {
        None => println!("DirectML.dll: not loaded"),
        Some(path) => println!("DirectML.dll: loaded from {}", path.display()),
    }
    module_path("DirectML.dll")
}

#[cfg(not(windows))]
fn probe_bare_load(_name: &str) {}

#[cfg(not(windows))]
fn planted_modules_from_system32() -> bool {
    true
}

#[cfg(not(windows))]
fn in_system32(_dir: &std::path::Path) -> bool {
    false
}

#[cfg(not(windows))]
fn loaded_directml() -> Option<PathBuf> {
    None
}
