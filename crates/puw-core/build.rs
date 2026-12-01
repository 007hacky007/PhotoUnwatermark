//! Link arguments for the examples (the app emits its own): DirectML.dll is delay-loaded and the
//! image searches System32 only for its imports.
//!
//! With a self-built ORT (ORT_LIB_PATH, scripts/build-ort.ps1) it also links the libraries that
//! ort-sys looks for at the wrong place in a Visual Studio build tree: protobuf's utf8_range and
//! ORT's model_package.

use std::path::Path;

fn main() {
    println!("cargo:rerun-if-env-changed=ORT_LIB_PATH");
    let target = std::env::var("TARGET").unwrap_or_default();
    if target == "x86_64-pc-windows-msvc" {
        for arg in [
            "/DELAYLOAD:DirectML.dll",
            "delayimp.lib",
            "/DEPENDENTLOADFLAG:0x800",
        ] {
            println!("cargo:rustc-link-arg-examples={arg}");
        }
        if let Ok(ort) = std::env::var("ORT_LIB_PATH") {
            link_vs_tree_extras(Path::new(&ort));
        }
    }
}

/// `ort` is `<OutDir>/Release` of scripts/build-ort.ps1.
fn link_vs_tree_extras(ort: &Path) {
    let utf8 = ort.join("_deps/protobuf-build/third_party/utf8_range/Release");
    let extras = [
        (utf8.clone(), "libutf8_validity"),
        (utf8, "libutf8_range"),
        (ort.join("model_package/Release"), "model_package"),
    ];
    for (dir, lib) in extras {
        if dir.join(format!("{lib}.lib")).is_file() {
            println!("cargo:rustc-link-search=native={}", dir.display());
            println!("cargo:rustc-link-lib=static={lib}");
        }
    }
}
