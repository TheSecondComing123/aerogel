//! Explicit developer-only physical Mac probe. Do not launch from hosted CI.
#[cfg(feature = "sck-proof")]
fn main() -> Result<(), String> {
    if std::env::args().skip(1).collect::<Vec<_>>() != ["--dev-sck"] {
        return Err("Explicit use only: sck-developer --dev-sck".into());
    }
    call::run_developer_harness()
}

#[cfg(not(feature = "sck-proof"))]
fn main() {
    eprintln!("Not enabled; build with --features sck-proof, then explicitly choose --dev-sck.");
    std::process::exit(1);
}
