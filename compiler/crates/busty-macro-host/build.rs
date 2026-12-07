//! Record the release of the compiler that built this host. The bridge's ABI is
//! locked to the sysroot that built both the host and the proc-macro dylib, so a
//! measurement of the host without the release beside it is a measurement of an
//! unknown protocol.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let Ok(output) = std::process::Command::new(rustc).arg("-vV").output() else { return };
    let text = String::from_utf8_lossy(&output.stdout);
    if let Some(release) = text.lines().find_map(|line| line.strip_prefix("release: ")) {
        println!("cargo:rustc-env=BUSTY_RUSTC_RELEASE={release}");
    }
}
