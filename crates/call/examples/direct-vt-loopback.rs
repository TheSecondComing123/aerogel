//! Explicit local-only synthetic pre-encoded video proof. No app wiring or physical capture.
#[cfg(all(target_os = "macos", feature = "direct-vt"))]
#[path = "direct_vt_publisher/run.rs"]
mod run;

#[cfg(all(target_os = "macos", feature = "direct-vt"))]
#[tokio::main(flavor = "current_thread")]
async fn main() {
    if let Err(reason) = run::main().await {
        eprintln!("DIRECT_VT_FAILED {reason}");
        std::process::exit(1);
    }
}

#[cfg(not(all(target_os = "macos", feature = "direct-vt")))]
fn main() {
    eprintln!("Requires a Mac and explicit --features direct-vt; no capture started.");
    std::process::exit(1);
}
