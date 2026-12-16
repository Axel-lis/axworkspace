fn main() {
    let v = std::process::Command::new("rustc")
        .arg("--version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_else(|_| "unknown".into());
    println!("cargo:rustc-env=RUSTC_VERSION={v}");
    println!("cargo:rerun-if-changed=build.rs");
}
