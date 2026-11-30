//! Link arguments for the examples (the app emits its own): DirectML.dll is delay-loaded and the
//! image searches System32 only for its imports.

fn main() {
    let target = std::env::var("TARGET").unwrap_or_default();
    if target == "x86_64-pc-windows-msvc" {
        for arg in [
            "/DELAYLOAD:DirectML.dll",
            "delayimp.lib",
            "/DEPENDENTLOADFLAG:0x800",
        ] {
            println!("cargo:rustc-link-arg-examples={arg}");
        }
    }
}
