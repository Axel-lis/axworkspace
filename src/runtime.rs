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
            let mut line = format!("\"{}\"", executable.display());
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
