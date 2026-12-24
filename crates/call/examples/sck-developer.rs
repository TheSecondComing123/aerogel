//! Explicit developer-only physical Mac probe. Do not launch from hosted CI.
#[cfg(feature = "sck-proof")]
fn main() -> Result<(), String> {
    // Harness validates the explicit flag and encoder preference before any OS initialization.
    call::run_developer_harness()
}

#[cfg(not(feature = "sck-proof"))]
fn main() {
    eprintln!("Not enabled; build with --features sck-proof, then explicitly choose --dev-sck.");
    std::process::exit(1);
}
