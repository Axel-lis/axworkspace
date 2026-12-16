//! Configuración personal + defaults genéricos de WSX.
//!
//! La implementación no contiene rutas de usuario ni asignaciones de negocio:
//! todo lo específico del entorno vive en `config.toml` (o `WSX_CONFIG`).
use crate::runtime::RuntimeKind;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum McpPolicy {
    Base,
    #[default]
    OnDemand,
    Disabled,
}

impl std::fmt::Display for McpPolicy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Base => "base",
            Self::OnDemand => "on-demand",
            Self::Disabled => "disabled",
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SkillMode {
    #[default]
    Required,
    OnDemand,
    Disabled,
}

impl SkillMode {
    pub const ALL: [Self; 3] = [Self::Required, Self::OnDemand, Self::Disabled];

    pub fn label(self) -> &'static str {
        match self {
            Self::Required => "Requerida",
            Self::OnDemand => "Bajo demanda",
            Self::Disabled => "Deshabilitada",
        }
    }

    pub fn value(self) -> &'static str {
        match self {
            Self::Required => "required",
            Self::OnDemand => "on-demand",
            Self::Disabled => "disabled",
        }
    }
}

impl std::fmt::Display for SkillMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.value())
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiDensity {
    #[default]
    Comfortable,
    Compact,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct UiPreferences {
    pub density: UiDensity,
    pub confirm_sensitive_launch: bool,
}

impl Default for UiPreferences {
    fn default() -> Self {
        Self {
            density: UiDensity::Comfortable,
            confirm_sensitive_launch: true,
        }
    }
}

impl UiPreferences {
    fn is_default(value: &UiPreferences) -> bool {
        *value == Self::default()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Assignment {
    pub skill: String,
    #[serde(default)]
    pub workspace: Option<String>,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub infrastructure: bool,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub mode: SkillMode,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Config {
    /// Directorio que contiene los repositorios/workspaces.
    pub root: PathBuf,
    /// Directorio que contiene las skills (`<dir>/SKILL.md`).
    pub skills_dir: PathBuf,
    /// Estado local de WSX (sesiones, futuros registros). Nunca credenciales.
    pub state_dir: PathBuf,
    /// Overrides opcionales de configuración de runtimes (si faltan se derivan genéricamente).
    pub opencode_config: Option<PathBuf>,
    pub codex_config: Option<PathBuf>,
    /// Mapa opcional workspace -> alias visible.
    pub aliases: BTreeMap<String, String>,
    /// Política por nombre de MCP (base, on-demand, disabled).
    pub mcp_policies: BTreeMap<String, McpPolicy>,
    /// Asignaciones iniciales/recurrentes de skills a workspaces.
    pub assignments: Vec<Assignment>,
    /// Skills detectadas que requieren revisión antes de asignarse.
    pub pending_skill_review: Vec<String>,
    /// Workspaces marcados como favoritos en la GUI (nombres reales).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub favorites: Vec<String>,
    /// Runtime predeterminado elegido en la GUI. `None` significa OpenCode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_runtime: Option<RuntimeKind>,
    /// Preferencias visuales de la GUI.
    #[serde(default, skip_serializing_if = "UiPreferences::is_default")]
    pub preferences: UiPreferences,
}

impl Default for Config {
    fn default() -> Self {
        let home = home_dir();
        let root = std::env::current_dir().unwrap_or_else(|_| home.clone());
        let skills_dir = root.join("skills");
        let state_dir = home.join(".local").join("state").join("wsx");
        Self {
            root,
            skills_dir,
            state_dir,
            opencode_config: None,
            codex_config: None,
            aliases: BTreeMap::new(),
            mcp_policies: BTreeMap::new(),
            assignments: Vec::new(),
            pending_skill_review: Vec::new(),
            favorites: Vec::new(),
            default_runtime: None,
            preferences: UiPreferences::default(),
        }
    }
}

impl Config {
    pub fn effective_runtime(&self) -> RuntimeKind {
        self.default_runtime.unwrap_or(RuntimeKind::Opencode)
    }

    pub fn opencode_config_path(&self) -> PathBuf {
        self.opencode_config
            .clone()
            .unwrap_or_else(|| config_home().join("opencode").join("opencode.json"))
    }

    pub fn codex_config_path(&self) -> PathBuf {
        self.codex_config
            .clone()
            .unwrap_or_else(|| home_dir().join(".codex").join("config.toml"))
    }
}

fn config_home() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".config"))
}

impl Config {
    pub fn validate(&self) -> Result<()> {
        if self.root.as_os_str().is_empty() {
            anyhow::bail!("config inválida: `root` no puede estar vacío");
        }
        if self.skills_dir.as_os_str().is_empty() {
            anyhow::bail!("config inválida: `skills_dir` no puede estar vacío");
        }
        if self.state_dir.as_os_str().is_empty() {
            anyhow::bail!("config inválida: `state_dir` no puede estar vacío");
        }
        for assignment in &self.assignments {
            if assignment.skill.trim().is_empty() {
                anyhow::bail!("config inválida: una asignación no tiene skill");
            }
        }
        Ok(())
    }

    pub fn validate_for_save(&self) -> Result<()> {
        self.validate()?;
        if !self.root.is_dir() {
            anyhow::bail!(
                "root debe ser un directorio existente: {}",
                self.root.display()
            );
        }
        if !self.skills_dir.is_dir() {
            anyhow::bail!(
                "skills_dir debe ser un directorio existente: {}",
                self.skills_dir.display()
            );
        }
        Ok(())
    }
}

pub fn home_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .filter(|v| !v.is_empty())
        .or_else(|| std::env::var_os("HOME").filter(|v| !v.is_empty()))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Ruta de la configuración activa: `WSX_CONFIG` o `~/.local/share/wsx/config.toml`.
pub fn config_path() -> PathBuf {
    std::env::var_os("WSX_CONFIG")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            home_dir()
                .join(".local")
                .join("share")
                .join("wsx")
                .join("config.toml")
        })
}

/// Carga la configuración activa. Ausente => defaults; inválida => error claro.
pub fn load() -> Result<Config> {
    load_from(&config_path())
}

pub fn load_from(path: &Path) -> Result<Config> {
    match std::fs::read_to_string(path) {
        Ok(text) => {
            let cfg: Config = toml::from_str(&text)
                .with_context(|| format!("configuración TOML inválida en {}", path.display()))?;
            cfg.validate()?;
            Ok(cfg)
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(err) => Err(err).with_context(|| format!("no se pudo leer {}", path.display())),
    }
}

/// Guarda la configuración propia con escritura temporal + rename en el mismo directorio.
pub fn save_to(path: &Path, cfg: &Config) -> Result<()> {
    cfg.validate_for_save()?;
    let text = toml::to_string_pretty(cfg)
        .with_context(|| format!("no se pudo serializar la configuración {}", path.display()))?;
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("no se pudo crear {}", parent.display()))?;
    }
    std::fs::create_dir_all(&cfg.state_dir)
        .with_context(|| format!("no se pudo crear state_dir {}", cfg.state_dir.display()))?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("config.toml");
    let tmp_name = format!(".{file_name}.tmp-{}", std::process::id());
    let tmp = path.with_file_name(tmp_name);
    std::fs::write(&tmp, text)
        .with_context(|| format!("no se pudo escribir {}", tmp.display()))?;
    if path.is_file() {
        let backup = path.with_file_name(format!("{file_name}.bak"));
        if let Err(err) = std::fs::copy(path, &backup) {
            let _ = std::fs::remove_file(&tmp);
            return Err(err).with_context(|| {
                format!("no se pudo crear la copia de seguridad {}", backup.display())
            });
        }
    }
    if let Err(err) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(err).with_context(|| format!("no se pudo guardar {}", path.display()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "wsx-config-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("config.toml")
    }

    #[test]
    fn missing_config_uses_defaults() {
        let file = temp_file("missing");
        let cfg = load_from(&file).unwrap();
        assert_eq!(cfg.root, Config::default().root);
        assert!(cfg.assignments.is_empty());
        std::fs::remove_dir_all(file.parent().unwrap()).ok();
    }

    #[test]
    fn parses_personal_config() {
        let file = temp_file("valid");
        std::fs::write(
            &file,
            r#"
root = "D:/work"
skills_dir = "D:/work/skills"
state_dir = "D:/state/wsx"

[mcp_policies]
context7 = "base"
playwright = "on-demand"

[[assignments]]
skill = "example-skill"
workspace = "example-repo"
role = "review"
"#,
        )
        .unwrap();
        let cfg = load_from(&file).unwrap();
        assert_eq!(cfg.root, PathBuf::from("D:/work"));
        assert_eq!(cfg.mcp_policies["context7"], McpPolicy::Base);
        assert_eq!(cfg.mcp_policies["playwright"], McpPolicy::OnDemand);
        assert_eq!(cfg.assignments.len(), 1);
        assert_eq!(
            cfg.assignments[0].workspace.as_deref(),
            Some("example-repo")
        );
        std::fs::remove_dir_all(file.parent().unwrap()).ok();
    }

    #[test]
    fn saves_and_reloads_new_fields() {
        let file = temp_file("save");
        let base = file.parent().unwrap().to_path_buf();
        let root = base.join("root");
        let skills_dir = base.join("skills");
        let state_dir = base.join("state");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&skills_dir).unwrap();
        let mut cfg = Config {
            root: root.clone(),
            skills_dir,
            state_dir,
            ..Config::default()
        };
        cfg.favorites = vec!["demo".to_owned()];
        cfg.default_runtime = Some(RuntimeKind::Codex);
        cfg.preferences.density = UiDensity::Compact;
        save_to(&file, &cfg).unwrap();
        let loaded = load_from(&file).unwrap();
        assert_eq!(loaded.favorites, vec!["demo".to_owned()]);
        assert_eq!(loaded.default_runtime, Some(RuntimeKind::Codex));
        assert_eq!(loaded.preferences.density, UiDensity::Compact);
        cfg.favorites = vec!["demo".to_owned(), "otro".to_owned()];
        save_to(&file, &cfg).unwrap();
        let backup = load_from(&base.join("config.toml.bak")).unwrap();
        assert_eq!(backup.favorites, vec!["demo".to_owned()]);
        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn invalid_config_is_an_error() {
        let file = temp_file("invalid");
        std::fs::write(&file, "root = [no-es-toml").unwrap();
        let err = load_from(&file).unwrap_err();
        assert!(err.to_string().contains("configuración TOML inválida"));
        std::fs::remove_dir_all(file.parent().unwrap()).ok();
    }
}
