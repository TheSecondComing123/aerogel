//! Builds words.swift into the app: Apple's speech models are only reached from Swift.
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=src/words.swift");
    let out = std::env::var("OUT_DIR").unwrap();
    let run = |command: &mut Command| {
        let output = command.output().unwrap_or_else(|e| panic!("{command:?}: {e}"));
        assert!(output.status.success(), "{command:?}\n{}", String::from_utf8_lossy(&output.stderr));
        String::from_utf8(output.stdout).unwrap().trim().to_string()
    };
    let mut swiftc = Command::new("xcrun");
    swiftc.args(["swiftc", "-O", "-parse-as-library", "-emit-library", "-static", "-module-name", "words"]);
    // As old as the app runs on. What is newer is only used where it is there.
    let arch = if std::env::var("CARGO_CFG_TARGET_ARCH").unwrap() == "aarch64" { "arm64" } else { "x86_64" };
    swiftc.args(["-target", &format!("{arch}-apple-macosx15.0"), "-module-cache-path", &format!("{out}/modules")]);
    if std::env::var_os("CARGO_FEATURE_SHOT").is_some() {
        swiftc.args(["-D", "SHOT"]);
    }
    run(swiftc.args(["src/words.swift", "-o", &format!("{out}/libwords.a")]));
    let sdk = run(Command::new("xcrun").arg("--show-sdk-path"));
    println!("cargo:rustc-link-search=native={out}");
    println!("cargo:rustc-link-search=native={sdk}/usr/lib/swift");
    println!("cargo:rustc-link-lib=static=words");
}
