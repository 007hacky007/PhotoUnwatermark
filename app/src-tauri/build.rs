fn main() {
    puw_build_link_args();
    tauri_build::build()
}

/// DirectML.dll is loaded on first use, from a folder the app picks, and never from the exe's
/// folder (see `puw_core::harden_dll_search`).
fn puw_build_link_args() {
    let target = std::env::var("TARGET").unwrap_or_default();
    if target == "x86_64-pc-windows-msvc" {
        for arg in [
            "/DELAYLOAD:DirectML.dll",
            "delayimp.lib",
            "/DEPENDENTLOADFLAG:0x800",
        ] {
            println!("cargo:rustc-link-arg-bins={arg}");
        }
    }
}
