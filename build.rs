fn main() {
    let v = std::process::Command::new("rustc")
        .arg("--version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_else(|_| "unknown".into());
    println!("cargo:rustc-env=RUSTC_VERSION={v}");
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(target_os = "windows")]
    embed_icon();
}

#[cfg(target_os = "windows")]
fn embed_icon() {
    use std::path::PathBuf;
    use std::process::Command;

    println!("cargo:rerun-if-changed=assets/axworkspace.rc");
    println!("cargo:rerun-if-changed=assets/axworkspace.ico");

    let manifest_dir = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let rc = find_rc()
        .expect("rc.exe del Windows SDK no encontrado; instalá Windows SDK o agregalo al PATH");
    let res = out_dir.join("axworkspace.res");
    let status = Command::new(&rc)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res)
        .arg(manifest_dir.join("assets/axworkspace.rc"))
        .current_dir(&manifest_dir)
        .status()
        .unwrap_or_else(|error| panic!("no se pudo ejecutar {}: {error}", rc.display()));
    assert!(
        status.success(),
        "rc.exe falló al compilar assets/axworkspace.rc ({status})"
    );
    println!("cargo:rustc-link-arg-bins={}", res.display());
}

#[cfg(target_os = "windows")]
fn find_rc() -> Option<std::path::PathBuf> {
    use std::path::PathBuf;

    if let Some(path) = std::env::var_os("RC").map(PathBuf::from) {
        if path.is_file() {
            return Some(path);
        }
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join("rc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    let arch = match std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("x86_64") => "x64",
        Ok("aarch64") => "arm64",
        _ => "x86",
    };
    let mut roots = vec![];
    for key in ["WindowsSdkDir", "ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(root) = std::env::var_os(key) {
            let root = PathBuf::from(root);
            let bin = root.join("bin");
            if bin.is_dir() {
                roots.push(bin);
            }
            let kits = root.join("Windows Kits").join("10").join("bin");
            if kits.is_dir() {
                roots.push(kits);
            }
        }
    }
    for bin in roots {
        let direct = bin.join(arch).join("rc.exe");
        if direct.is_file() {
            return Some(direct);
        }
        let Ok(entries) = std::fs::read_dir(&bin) else {
            continue;
        };
        let mut versions: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.is_dir()
                    && path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| name.starts_with("10."))
            })
            .collect();
        versions.sort();
        for version in versions.into_iter().rev() {
            let candidate = version.join(arch).join("rc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}
