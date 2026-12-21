//! Runtime adapters: discovery de OpenCode/Codex/Hermes y lanzamiento real.
use crate::registry::find_executable;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Procesos internos (git, discovery, versiones, PowerShell auxiliar) sin consola visible.
pub(crate) fn hidden_command(program: impl AsRef<OsStr>) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Normaliza separadores para herramientas de shell de Windows (explorer/cmd).
#[cfg(windows)]
pub(crate) fn windows_shell_path(path: &Path) -> std::ffi::OsString {
    path.to_string_lossy().replace('/', "\\").into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum RuntimeKind {
    #[value(name = "opencode")]
    Opencode,
    #[value(name = "codex")]
    Codex,
    #[value(name = "hermes")]
    Hermes,
}

impl RuntimeKind {
    pub fn binary_name(self) -> &'static str {
        match self {
            Self::Opencode => "opencode",
            Self::Codex => "codex",
            Self::Hermes => "hermes",
        }
    }
}

impl std::fmt::Display for RuntimeKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.binary_name())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeInfo {
    pub runtime: RuntimeKind,
    pub executable: Option<PathBuf>,
    pub available: bool,
    pub version: Option<String>,
    pub priority: u8,
}

pub fn executable_for(kind: RuntimeKind) -> Option<PathBuf> {
    find_executable(kind.binary_name())
}

/// Quita secuencias ANSI CSI para parsear salida de CLIs sin depender de flags.
pub fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '\u{1b}' {
            out.push(ch);
            continue;
        }
        if chars.peek() == Some(&'[') {
            chars.next();
            for next in chars.by_ref() {
                if ('@'..='~').contains(&next) {
                    break;
                }
            }
        }
    }
    out
}

fn command_for(executable: &Path, args: &[&str]) -> Command {
    let is_windows_script = cfg!(windows)
        && executable
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| {
                e.eq_ignore_ascii_case("cmd")
                    || e.eq_ignore_ascii_case("bat")
                    || e.eq_ignore_ascii_case("com")
            });
    if is_windows_script {
        let mut cmd = hidden_command("cmd.exe");
        cmd.arg("/C").arg(executable).args(args);
        cmd
    } else {
        let mut cmd = hidden_command(executable);
        cmd.args(args);
        cmd
    }
}

pub fn run_output(executable: &Path, args: &[&str]) -> std::io::Result<std::process::Output> {
    command_for(executable, args).output()
}

fn version_for(executable: &Path) -> Option<String> {
    let output = run_output(executable, &["--version"]).ok()?;
    let mut combined = String::from_utf8_lossy(&output.stdout).into_owned();
    combined.push_str(&String::from_utf8_lossy(&output.stderr));
    let clean = strip_ansi(&combined);
    clean
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_owned)
}

pub fn detect_runtimes() -> Vec<RuntimeInfo> {
    [
        (RuntimeKind::Opencode, 1),
        (RuntimeKind::Codex, 2),
        (RuntimeKind::Hermes, 3),
    ]
    .into_iter()
    .map(|(runtime, priority)| {
        let executable = executable_for(runtime);
        let version = executable.as_deref().and_then(version_for);
        RuntimeInfo {
            runtime,
            available: executable.is_some(),
            executable,
            version,
            priority,
        }
    })
    .collect()
}

#[cfg(windows)]
fn ps_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

/// Entrecomilla un argumento para `Start-Process -ArgumentList` en PS 5.1, que une el
/// array con espacios SIN entrecomillar: un prompt con espacios llegaba partido en
/// varios argv (OpenCode lo interpretaba como rutas de proyecto y moría al instante).
/// Escapa comillas y barras antes de comilla/final según la regla CRT de Windows.
#[cfg(windows)]
fn ps_native_arg(value: &str) -> String {
    if !(value.contains(' ') || value.contains('\t') || value.contains('"')) {
        return value.to_owned();
    }
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if matches!(chars.peek(), Some('"') | None) {
                    out.push_str("\\\\");
                } else {
                    out.push('\\');
                }
            }
            '"' => out.push_str("\\\""),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

#[cfg(windows)]
fn spawn_via_powershell(
    executable: &Path,
    args: &[&str],
    cwd: &Path,
    envs: &[(&str, &str)],
) -> Result<u32> {
    let ps = find_executable("powershell")
        .or_else(|| find_executable("pwsh"))
        .unwrap_or_else(|| PathBuf::from("powershell.exe"));

    // Start-Process crea una consola nueva real, separada de los handles del proceso padre.
    let (file_path, start_args) =
        if executable
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| {
                e.eq_ignore_ascii_case("cmd")
                    || e.eq_ignore_ascii_case("bat")
                    || e.eq_ignore_ascii_case("com")
            })
        {
            // cmd /C pela el par de comillas externo de su línea: se envuelve la línea
            // completa en comillas extra para que ese strip deje `"exe" "args"` intacto
            // (con rutas con espacios y argumentos Unicode incluidos).
            let mut line = format!("\"\"{}\"", executable.display());
            for arg in args {
                // cmd.exe interpreta comillas/% fuera de un quoting perfecto: en esta
                // rama (shims .cmd/.bat) se neutraliza la entrada del usuario.
                let safe: String = arg
                    .chars()
                    .map(|c| match c {
                        '"' => '\'',
                        '%' => ' ',
                        '\r' | '\n' => ' ',
                        other => other,
                    })
                    .collect();
                line.push(' ');
                line.push_str(&format!("\"{safe}\""));
            }
            line.push('"');
            (PathBuf::from("cmd.exe"), vec!["/C".to_owned(), line])
        } else {
            (
                executable.to_path_buf(),
                args.iter().map(|a| ps_native_arg(a)).collect(),
            )
        };

    let mut statements = vec![];
    for (key, value) in envs {
        let sanitized = value.replace(['\r', '\n'], " ");
        statements.push(format!("$env:{} = {}", key, ps_quote(&sanitized)));
    }
    let mut start = format!(
        "Start-Process -FilePath {} -WorkingDirectory {} -PassThru",
        ps_quote(&file_path.to_string_lossy()),
        ps_quote(&cwd.to_string_lossy())
    );
    if !start_args.is_empty() {
        let list = start_args
            .iter()
            .map(|arg| ps_quote(arg))
            .collect::<Vec<_>>()
            .join(", ");
        start.push_str(&format!(" -ArgumentList @({list})"));
    }
    statements.push(format!("$wsxChild = {start}"));
    statements.push("Write-Output $wsxChild.Id".to_owned());
    let script = statements.join("; ");

    let output = hidden_command(&ps)
        .args(["-NoProfile", "-Command", &script])
        .output()
        .with_context(|| format!("no se pudo invocar {}", ps.display()))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!(
            "Start-Process falló al lanzar {}: {}",
            executable.display(),
            stderr.trim()
        );
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    stdout
        .lines()
        .filter_map(|line| line.trim().parse::<u32>().ok())
        .next_back()
        .with_context(|| {
            format!(
                "no se obtuvo PID al lanzar {} (salida: {})",
                executable.display(),
                stdout.trim()
            )
        })
}

/// Lanza un ejecutable en una consola nueva (Windows) y devuelve el PID.
pub fn spawn_in_new_console(
    executable: &Path,
    args: &[&str],
    cwd: &Path,
    envs: &[(&str, &str)],
) -> Result<u32> {
    #[cfg(windows)]
    {
        spawn_via_powershell(executable, args, cwd, envs)
    }
    #[cfg(not(windows))]
    {
        let mut cmd = command_for(executable, args);
        cmd.current_dir(cwd);
        for (key, value) in envs {
            cmd.env(key, value);
        }
        let child = cmd.spawn().with_context(|| {
            format!(
                "no se pudo lanzar {} en {}",
                executable.display(),
                cwd.display()
            )
        })?;
        Ok(child.id())
    }
}

/// Abre una terminal nueva en el workspace. Devuelve el PID del shell.
pub fn open_shell(cwd: &Path) -> Result<u32> {
    #[cfg(windows)]
    {
        let shell = find_executable("pwsh")
            .or_else(|| find_executable("powershell"))
            .unwrap_or_else(|| PathBuf::from("powershell.exe"));
        spawn_in_new_console(&shell, &["-NoLogo", "-NoExit"], cwd, &[])
    }
    #[cfg(not(windows))]
    {
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_owned());
        let child = Command::new(shell)
            .current_dir(cwd)
            .spawn()
            .with_context(|| format!("no se pudo abrir terminal en {}", cwd.display()))?;
        Ok(child.id())
    }
}

/// Abre VS Code en el directorio indicado, sin dejar una consola auxiliar visible.
pub fn open_visual_studio_code(cwd: &Path) -> Result<()> {
    let executable = find_executable("code")
        .with_context(|| "Visual Studio Code (`code`) no está en PATH".to_owned())?;
    let cwd_text = cwd.to_string_lossy();
    let mut cmd = command_for(&executable, &[cwd_text.as_ref()]);
    cmd.current_dir(cwd);
    let status = cmd
        .status()
        .with_context(|| format!("no se pudo ejecutar {}", executable.display()))?;
    if !status.success() {
        anyhow::bail!(
            "Visual Studio Code terminó con {} al abrir {}",
            status,
            cwd.display()
        );
    }
    Ok(())
}

/// Abre una URL en el navegador predeterminado, sin consola auxiliar visible.
pub fn open_url(url: &str) -> Result<()> {
    #[cfg(windows)]
    {
        hidden_command("rundll32.exe")
            .arg("url.dll,FileProtocolHandler")
            .arg(url)
            .spawn()
            .with_context(|| format!("no se pudo abrir la URL {url}"))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(url)
            .spawn()
            .with_context(|| format!("no se pudo abrir la URL {url}"))?;
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(url)
            .spawn()
            .with_context(|| format!("no se pudo abrir la URL {url}"))?;
    }
    Ok(())
}

pub fn resolve_runtime_name(agent: &str) -> Result<RuntimeKind> {
    match agent.trim().to_ascii_lowercase().as_str() {
        "opencode" | "open-code" => Ok(RuntimeKind::Opencode),
        "codex" => Ok(RuntimeKind::Codex),
        "hermes" => Ok(RuntimeKind::Hermes),
        other => anyhow::bail!("agente no soportado: {other} (usar opencode, codex o hermes)"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_csi_sequences() {
        let raw = "\u{1b}[90m┌\u{1b}[39m MCP Servers\n\u{1b}[34m●\u{1b}[39m ✓ context7 connected";
        let clean = strip_ansi(raw);
        assert!(!clean.contains('\u{1b}'));
        assert!(clean.contains("context7 connected"));
    }

    #[test]
    fn resolves_runtime_names() {
        assert_eq!(
            resolve_runtime_name("OpenCode").unwrap(),
            RuntimeKind::Opencode
        );
        assert!(resolve_runtime_name("otro").is_err());
    }

    #[cfg(windows)]
    #[test]
    fn ps_native_arg_quotes_spaces_and_quotes() {
        assert_eq!(ps_native_arg("--prompt"), "--prompt");
        assert_eq!(ps_native_arg("hello world"), "\"hello world\"");
        assert_eq!(ps_native_arg("say \"hi\""), "\"say \\\"hi\\\"\"");
        assert_eq!(ps_native_arg("a b\\"), "\"a b\\\\\"");
    }

    #[cfg(windows)]
    #[test]
    fn windows_shell_path_normalizes_separators() {
        assert_eq!(
            windows_shell_path(Path::new("C:/Users/demo/project")),
            std::ffi::OsString::from(r"C:\Users\demo\project")
        );
    }

    // ponytail: detector por pares conocidos de doble codificación UTF-8→CP1252→UTF-8.
    // Ã/Â seguidos de U+00A0..U+00BF, o â/Ã/Â seguidos de puntuación CP1252 (bytes
    // 0x80..0x9F: €, †, ', š, …), son mojibake; el español legítimo no usa esa forma.
    fn contains_mojibake(text: &str) -> bool {
        if text.contains('\u{fffd}') {
            return true;
        }
        const CP1252_SPECIALS: &str = "\u{20ac}\u{201a}\u{0192}\u{201e}\u{2026}\u{2020}\u{2021}\u{02c6}\u{2030}\u{0160}\u{2039}\u{0152}\u{017d}\u{2018}\u{2019}\u{201c}\u{201d}\u{2022}\u{2013}\u{2014}\u{02dc}\u{2122}\u{0161}\u{203a}\u{0153}\u{017e}\u{0178}";
        let chars: Vec<char> = text.chars().collect();
        chars.windows(2).any(|w| {
            let (a, b) = (w[0], w[1]);
            (matches!(a, '\u{00c3}' | '\u{00c2}') && ('\u{00a0}'..='\u{00bf}').contains(&b))
                || (matches!(a, '\u{00c3}' | '\u{00c2}' | '\u{00e2}')
                    && CP1252_SPECIALS.contains(b))
        })
    }

    #[test]
    fn mojibake_detector_flags_known_patterns_without_false_positives() {
        // Fixtures construidos por codepoints: el fuente nunca contiene la corrupción literal.
        let from = |cs: &[char]| cs.iter().collect::<String>();
        assert!(contains_mojibake(&format!(
            "Configuraci{}n",
            from(&['\u{00c3}', '\u{00b3}'])
        )));
        assert!(contains_mojibake(&format!(
            "Codex {} agregar",
            from(&['\u{00c2}', '\u{00b7}'])
        )));
        assert!(contains_mojibake(&format!(
            "Elegir{}",
            from(&['\u{00e2}', '\u{20ac}', '\u{00a6}'])
        )));
        assert!(contains_mojibake(&format!(
            "a{}b",
            from(&['\u{00e2}', '\u{2020}', '\u{2019}'])
        )));
        assert!(contains_mojibake("\u{fffd}"));
        assert!(!contains_mojibake(
            "Configuración · sesión … → ⚠ áéíóúüñ ¿¡ «hola» — prueba"
        ));
    }

    #[test]
    fn own_sources_have_no_mojibake_or_question_loss() {
        fn has_word_question_loss(text: &str) -> bool {
            let chars: Vec<char> = text.chars().collect();
            chars.windows(3).any(|w| {
                w[1] == '?' && w[0].is_alphanumeric() && w[2].is_alphanumeric()
            })
        }
        fn walk(dir: &Path, bad: &mut Vec<PathBuf>) {
            let entries = match std::fs::read_dir(dir) {
                Ok(entries) => entries,
                Err(_) => return,
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                if path.is_dir() {
                    if name != "target" && name != ".git" {
                        walk(&path, bad);
                    }
                    continue;
                }
                let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
                if !matches!(ext, "rs" | "md" | "toml") {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(&path) else {
                    bad.push(path);
                    continue;
                };
                if contains_mojibake(&text) || (ext == "md" && has_word_question_loss(&text)) {
                    bad.push(path);
                }
            }
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut bad = Vec::new();
        walk(&root.join("src"), &mut bad);
        walk(&root.join("docs"), &mut bad);
        for file in ["README.md", "Cargo.toml", "build.rs"] {
            let path = root.join(file);
            if let Ok(text) = std::fs::read_to_string(&path) {
                let is_md = file.ends_with(".md");
                if contains_mojibake(&text) || (is_md && has_word_question_loss(&text)) {
                    bad.push(path);
                }
            }
        }
        assert!(bad.is_empty(), "fuentes propias con mojibake: {bad:?}");
    }

    #[cfg(windows)]
    #[test]
    fn powershell_launch_transport_preserves_unicode() {
        fn wait_output(path: &Path) -> String {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
            loop {
                if let Ok(text) = std::fs::read_to_string(path) {
                    if !text.is_empty() {
                        return text;
                    }
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "timeout esperando fixture en {}",
                    path.display()
                );
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
        let dir = std::env::temp_dir().join(format!(
            "wsx-utf8-transport-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("fixture.ps1");
        std::fs::write(
            &script,
            "[IO.File]::WriteAllText($env:WSX_FIXTURE_OUT, $args[0], [System.Text.UTF8Encoding]::new($false))\n",
        )
        .unwrap();
        let sample = "á é í ó ú ü ñ ¿ ¡ · … → ⚠";

        // Rama .exe: Start-Process directo con -ArgumentList.
        let out_exe = dir.join("out-exe.txt");
        let out_exe_text = out_exe.to_string_lossy().into_owned();
        let script_text = script.to_string_lossy().into_owned();
        spawn_via_powershell(
            Path::new("powershell.exe"),
            &[
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                &script_text,
                sample,
            ],
            &dir,
            &[("WSX_FIXTURE_OUT", &out_exe_text)],
        )
        .unwrap();
        assert_eq!(wait_output(&out_exe), sample);

        // Rama shim .cmd: cmd.exe /C con la línea entrecomillada, como producción.
        let shim = dir.join("fixture.cmd");
        std::fs::write(
            &shim,
            format!(
                "@powershell -NoProfile -ExecutionPolicy Bypass -File \"{}\" %*\r\n",
                script.display()
            ),
        )
        .unwrap();
        let out_cmd = dir.join("out-cmd.txt");
        let out_cmd_text = out_cmd.to_string_lossy().into_owned();
        spawn_via_powershell(&shim, &[sample], &dir, &[("WSX_FIXTURE_OUT", &out_cmd_text)])
            .unwrap();
        assert_eq!(wait_output(&out_cmd), sample);

        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(windows)]
    #[test]
    fn hidden_command_preserves_output_and_exit_code() {
        let output = run_output(
            Path::new("cmd.exe"),
            &["/C", "echo out & echo err 1>&2 & exit /b 7"],
        )
        .unwrap();
        assert_eq!(output.status.code(), Some(7));
        assert!(String::from_utf8_lossy(&output.stdout).contains("out"));
        assert!(String::from_utf8_lossy(&output.stderr).contains("err"));
    }
}
