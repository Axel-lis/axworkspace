//! Workspace Registry + Skill Registry + Doctor (solo lectura).
use crate::config::{self, Config};
use crate::runtime::hidden_command;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workspace {
    pub name: String,
    pub path: PathBuf,
    pub alias: Option<String>,
    pub branch: String,
    pub remote: Option<String>,
    pub dirty: bool,
    pub stack: Vec<String>,
    pub worktrees: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Skill {
    pub dir_name: String,
    pub name: String,
    pub description: Option<String>,
    pub file: PathBuf,
}

/// Descubre workspaces Git bajo `cfg.root`, incluyendo worktrees linkeados (`.git` archivo).
pub fn scan_workspaces(cfg: &Config) -> Result<Vec<Workspace>> {
    let mut out = vec![];
    let Ok(entries) = std::fs::read_dir(&cfg.root) else {
        return Ok(out);
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let Some(git_dir) = git_dir_for(&dir) else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        let alias = cfg.aliases.get(&name).cloned();
        let common = common_git_dir(&git_dir);
        out.push(Workspace {
            alias,
            branch: read_branch(&git_dir.join("HEAD")),
            remote: read_remote_config(&common.join("config"))
                .or_else(|| read_remote_config(&git_dir.join("config"))),
            dirty: is_dirty(&dir),
            stack: detect_stack(&dir),
            worktrees: count_worktrees(&common),
            path: dir,
            name,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

pub fn find_workspace(cfg: &Config, name: &str) -> Option<Workspace> {
    scan_workspaces(cfg).ok()?.into_iter().find(|workspace| {
        workspace.name.eq_ignore_ascii_case(name)
            || workspace
                .alias
                .as_deref()
                .is_some_and(|alias| alias.eq_ignore_ascii_case(name))
    })
}

/// Devuelve el git dir real para un checkout normal o un worktree linkeado.
fn git_dir_for(dir: &Path) -> Option<PathBuf> {
    let dot_git = dir.join(".git");
    if dot_git.is_dir() {
        let candidate = dot_git;
        return candidate.join("HEAD").is_file().then_some(candidate);
    }
    if dot_git.is_file() {
        let text = std::fs::read_to_string(&dot_git).ok()?;
        let raw = text.trim().strip_prefix("gitdir:")?.trim();
        let candidate = PathBuf::from(raw);
        let candidate = if candidate.is_absolute() {
            candidate
        } else {
            dir.join(candidate)
        };
        return candidate.join("HEAD").is_file().then_some(candidate);
    }
    None
}

fn common_git_dir(git_dir: &Path) -> PathBuf {
    let Some(text) = std::fs::read_to_string(git_dir.join("commondir")).ok() else {
        return git_dir.to_path_buf();
    };
    let raw = text.trim();
    if raw.is_empty() {
        return git_dir.to_path_buf();
    }
    let candidate = PathBuf::from(raw);
    if candidate.is_absolute() {
        candidate
    } else {
        git_dir.join(candidate)
    }
}

/// Canonical shared Git directory for an existing checkout or linked worktree.
/// Used only as identity evidence; it does not imply the same Engram project.
pub(crate) fn git_common_dir_for_workspace(path: &Path) -> Option<PathBuf> {
    let git_dir = git_dir_for(path)?;
    std::fs::canonicalize(common_git_dir(&git_dir)).ok()
}

fn read_branch(head: &Path) -> String {
    let text = std::fs::read_to_string(head).unwrap_or_default();
    let t = text.trim();
    match t.strip_prefix("ref: refs/heads/") {
        Some(b) => b.to_owned(),
        None => t.chars().take(12).collect(), // detached: short sha
    }
}

fn read_remote_config(config_file: &Path) -> Option<String> {
    // ponytail: scan lineal de `url = ...`; suficiente para el remote principal.
    let text = std::fs::read_to_string(config_file).ok()?;
    for line in text.lines() {
        let l = line.trim();
        if let Some(url) = l.strip_prefix("url = ") {
            return Some(url.trim().to_owned());
        }
    }
    None
}

fn is_dirty(dir: &Path) -> bool {
    // Falla cerrado: si git no responde, no afirmamos "clean".
    let Ok(out) = hidden_command("git")
        .args(["-C", &dir.to_string_lossy(), "status", "--porcelain"])
        .output()
    else {
        return true;
    };
    !out.stdout.is_empty()
}

fn detect_stack(dir: &Path) -> Vec<String> {
    let markers = [
        ("Cargo.toml", "Rust"),
        ("package.json", "Node"),
        ("composer.json", "PHP"),
        ("artisan", "Laravel"),
        ("pyproject.toml", "Python"),
        ("manage.py", "Python"),
        ("go.mod", "Go"),
        ("pom.xml", "Java"),
        ("Dockerfile", "Docker"),
        ("docker-compose.yml", "Docker"),
    ];
    let mut stack: Vec<&str> = vec![];
    for (file, label) in markers {
        if dir.join(file).exists() && !stack.contains(&label) {
            stack.push(label);
        }
    }
    stack.into_iter().map(str::to_owned).collect()
}

fn count_worktrees(common_git_dir: &Path) -> usize {
    std::fs::read_dir(common_git_dir.join("worktrees"))
        .map(|entries| entries.flatten().filter(|e| e.path().is_dir()).count())
        .unwrap_or(0)
}

/// Un worktree real reportado por `git worktree list --porcelain` (solo lectura).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorktreeInfo {
    pub path: PathBuf,
    /// Rama (`refs/heads/<name>` sin el prefijo); `None` si está detached o es bare.
    pub branch: Option<String>,
    /// SHA corto del HEAD, si Git lo reportó.
    pub head: Option<String>,
    pub bare: bool,
    pub locked: bool,
    pub prunable: bool,
    /// `Some(true/false)` = dirty/clean verificado; `None` = no verificado o no aplica.
    pub dirty: Option<bool>,
    pub is_main: bool,
}

/// Parsea la salida `--porcelain` de `git worktree list`. No ejecuta nada.
fn parse_worktree_list(output: &str) -> Vec<WorktreeInfo> {
    let mut out: Vec<WorktreeInfo> = vec![];
    let mut current: Option<WorktreeInfo> = None;
    for line in output.lines() {
        if line.is_empty() {
            if let Some(wt) = current.take() {
                let is_main = out.is_empty();
                out.push(WorktreeInfo {
                    is_main,
                    ..wt
                });
            }
            continue;
        }
        if let Some(path) = line.strip_prefix("worktree ") {
            if let Some(wt) = current.take() {
                let is_main = out.is_empty();
                out.push(WorktreeInfo {
                    is_main,
                    ..wt
                });
            }
            current = Some(WorktreeInfo {
                path: PathBuf::from(path.trim()),
                branch: None,
                head: None,
                bare: false,
                locked: false,
                prunable: false,
                dirty: None,
                is_main: false,
            });
            continue;
        }
        let Some(wt) = current.as_mut() else {
            continue;
        };
        if let Some(head) = line.strip_prefix("HEAD ") {
            wt.head = Some(head.trim().chars().take(12).collect());
        } else if let Some(branch) = line.strip_prefix("branch refs/heads/") {
            wt.branch = Some(branch.trim().to_owned());
        } else if line == "bare" {
            wt.bare = true;
        } else if line.starts_with("locked") {
            wt.locked = true;
        } else if line.starts_with("prunable") {
            wt.prunable = true;
        }
    }
    if let Some(wt) = current.take() {
        let is_main = out.is_empty();
        out.push(WorktreeInfo {
            is_main,
            ..wt
        });
    }
    out
}

/// Enumera los worktrees reales vía Git (lectura). Si Git falla, devuelve solo el checkout dado.
/// Con `with_status` verifica dirty por worktree no-bare (una llamada `git status` por worktree);
/// sin él, `dirty` queda `None` (no verificado) en vez de afirmar clean.
pub fn list_worktrees(dir: &Path, with_status: bool) -> Vec<WorktreeInfo> {
    let output = hidden_command("git")
        .args(["-C", &dir.to_string_lossy(), "worktree", "list", "--porcelain"])
        .output();
    let mut worktrees = match output {
        Ok(out) if out.status.success() => {
            parse_worktree_list(&String::from_utf8_lossy(&out.stdout))
        }
        _ => vec![],
    };
    if worktrees.is_empty() {
        worktrees.push(WorktreeInfo {
            path: dir.to_path_buf(),
            branch: git_dir_for(dir)
                .map(|git_dir| read_branch(&git_dir.join("HEAD")))
                .filter(|b| !b.is_empty()),
            head: None,
            bare: false,
            locked: false,
            prunable: false,
            dirty: None,
            is_main: true,
        });
    }
    if with_status {
        for wt in &mut worktrees {
            if !wt.bare {
                let status = hidden_command("git")
                    .args([
                        "-C",
                        &wt.path.to_string_lossy(),
                        "status",
                        "--porcelain",
                    ])
                    .output();
                wt.dirty = match status {
                    Ok(out) if out.status.success() => Some(!out.stdout.is_empty()),
                    _ => None,
                };
            }
        }
    }
    worktrees
}

/// Indexa skills: cada subdir con `SKILL.md`; excluye directorios de backup/ocultos.
pub fn scan_skills(cfg: &Config) -> Result<Vec<Skill>> {
    let mut out = vec![];
    let Ok(entries) = std::fs::read_dir(&cfg.skills_dir) else {
        return Ok(out);
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let dir_name = entry.file_name().to_string_lossy().into_owned();
        if is_ignored_skill_dir(&dir_name) {
            continue;
        }
        let file = dir.join("SKILL.md");
        if !file.is_file() {
            continue;
        }
        let name = read_frontmatter_field(&file, "name").unwrap_or_else(|| dir_name.clone());
        out.push(Skill {
            description: read_frontmatter_field(&file, "description"),
            dir_name,
            name,
            file,
        });
    }
    out.sort_by(|a, b| a.dir_name.cmp(&b.dir_name));
    Ok(out)
}

fn is_ignored_skill_dir(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    name.starts_with('.')
        || matches!(
            lower.as_str(),
            "backup"
                | "backups"
                | "obsolete"
                | "deprecated"
                | "archive"
                | "target"
                | "node_modules"
        )
}

fn read_frontmatter_field(file: &Path, field: &str) -> Option<String> {
    let text = std::fs::read_to_string(file).ok()?;
    let mut in_fm = false;
    let prefix = format!("{field}:");
    let mut lines = text.lines().take(80).peekable();
    while let Some(line) = lines.next() {
        let trimmed = line.trim();
        if trimmed == "---" {
            if in_fm {
                break;
            }
            in_fm = true;
            continue;
        }
        if !in_fm {
            continue;
        }
        let Some(value) = line.strip_prefix(&prefix) else {
            continue;
        };
        let value = value.trim();
        let block = value
            .strip_prefix('>')
            .or_else(|| value.strip_prefix('|'))
            .filter(|rest| rest.chars().all(|c| matches!(c, '+' | '-' | '0'..='9')));
        if block.is_some() {
            let mut parts = vec![];
            while let Some(next) = lines.peek() {
                if next.trim().is_empty() {
                    lines.next();
                    continue;
                }
                if !(next.starts_with(' ') || next.starts_with('\t')) {
                    break;
                }
                parts.push(next.trim());
                lines.next();
            }
            if !parts.is_empty() {
                return Some(parts.join(" "));
            }
            continue;
        }
        let value = value.trim_matches('"').trim();
        if !value.is_empty() {
            return Some(value.to_owned());
        }
    }
    None
}

/// Busca un ejecutable en PATH (soporta PATHEXT en Windows); prefiere `.exe`.
pub fn find_executable(name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    let pathext: Vec<String> = if cfg!(windows) {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_owned())
            .split(';')
            .filter(|s| !s.trim().is_empty())
            .map(str::to_owned)
            .collect()
    } else {
        vec![]
    };
    let mut candidates = vec![];
    for dir in std::env::split_paths(&path_var) {
        let direct = dir.join(name);
        if direct.is_file() {
            candidates.push(direct);
        }
        if cfg!(windows) && !name.contains('.') {
            for ext in &pathext {
                let candidate = dir.join(format!("{name}{}", ext.to_ascii_lowercase()));
                if candidate.is_file() && !candidates.contains(&candidate) {
                    candidates.push(candidate);
                }
            }
        }
    }
    if cfg!(windows) {
        if let Some(exe) = candidates.iter().find(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        }) {
            return Some(exe.clone());
        }
    }
    candidates.into_iter().next()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticGroup {
    Environment,
    Tools,
    Configuration,
    Repositories,
    Skills,
    Mcps,
    Runtimes,
}

impl DiagnosticGroup {
    pub const ALL: [Self; 7] = [
        Self::Environment,
        Self::Tools,
        Self::Configuration,
        Self::Repositories,
        Self::Skills,
        Self::Mcps,
        Self::Runtimes,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Environment => "Entorno",
            Self::Tools => "Herramientas",
            Self::Configuration => "Configuración",
            Self::Repositories => "Repositorios",
            Self::Skills => "Skills",
            Self::Mcps => "MCPs",
            Self::Runtimes => "Runtimes",
        }
    }
}

#[derive(Debug, Clone)]
pub struct DiagnosticCheck {
    pub group: DiagnosticGroup,
    pub key: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub struct DoctorReport {
    pub checks: Vec<DiagnosticCheck>,
    pub raw: String,
    pub workspaces: usize,
    pub skills: usize,
}

/// Diagnóstico verificable: existencia/versiones, sin leer credenciales.
pub fn doctor(cfg: &Config) -> Result<String> {
    let workspaces = scan_workspaces(cfg).map(|items| items.len()).unwrap_or_default();
    let skills = scan_skills(cfg).map(|items| items.len()).unwrap_or_default();
    doctor_with_counts(cfg, workspaces, skills)
}

/// Igual que [`doctor`], reutilizando los contadores de un discovery ya hecho.
pub(crate) fn doctor_with_counts(cfg: &Config, workspaces: usize, skills: usize) -> Result<String> {
    Ok(doctor_report(cfg, workspaces, skills)?.raw)
}

pub(crate) fn doctor_report(
    cfg: &Config,
    workspaces: usize,
    skills: usize,
) -> Result<DoctorReport> {
    let mut checks: Vec<DiagnosticCheck> = vec![];
    let mut push = |group: DiagnosticGroup, key: &str, ok: bool, detail: String| {
        checks.push(DiagnosticCheck {
            group,
            key: key.to_owned(),
            ok,
            detail,
        });
    };

    let cfg_path = config::config_path();
    push(
        DiagnosticGroup::Configuration,
        "config",
        cfg_path.is_file(),
        format!(
            "{} (ausente = defaults; WSX_CONFIG la sobrescribe)",
            cfg_path.display()
        ),
    );
    push(
        DiagnosticGroup::Environment,
        "root",
        cfg.root.is_dir(),
        cfg.root.to_string_lossy().into_owned(),
    );
    push(
        DiagnosticGroup::Environment,
        "skills",
        cfg.skills_dir.is_dir(),
        cfg.skills_dir.to_string_lossy().into_owned(),
    );
    push(
        DiagnosticGroup::Environment,
        "state_dir",
        cfg.state_dir.is_dir(),
        cfg.state_dir.to_string_lossy().into_owned(),
    );

    for key in ["git", "ssh", "code", "opencode", "codex", "hermes"] {
        match find_executable(key) {
            Some(path) => push(
                DiagnosticGroup::Tools,
                key,
                true,
                path.to_string_lossy().into_owned(),
            ),
            None => push(DiagnosticGroup::Tools, key, false, "no está en PATH".to_owned()),
        }
    }
    push(
        DiagnosticGroup::Environment,
        "rustc",
        true,
        env!("RUSTC_VERSION").to_owned(),
    );

    for (key, path) in [
        ("opencode config", cfg.opencode_config_path()),
        ("codex config", cfg.codex_config_path()),
    ] {
        push(
            DiagnosticGroup::Configuration,
            key,
            path.is_file(),
            path.to_string_lossy().into_owned(),
        );
    }

    let mut raw = String::new();
    for check in &checks {
        raw.push_str(&format!(
            "{} {:<18} {}\n",
            if check.ok { "ok" } else { "missing" },
            check.key,
            check.detail
        ));
    }
    raw.push_str(&format!("workspaces: {workspaces}\nskills: {skills}\n"));
    Ok(DoctorReport {
        checks,
        raw,
        workspaces,
        skills,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "wsx-registry-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn branch_from_ref() {
        let d = temp_dir("head");
        let h = d.join("HEAD");
        std::fs::write(&h, "ref: refs/heads/main\n").unwrap();
        assert_eq!(read_branch(&h), "main");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn branch_detached_shortens() {
        let d = temp_dir("detached");
        let h = d.join("HEAD");
        std::fs::write(&h, "abcdef1234567890abcdef\n").unwrap();
        assert_eq!(read_branch(&h).len(), 12);
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn remote_url_scan() {
        let d = temp_dir("gitcfg");
        let c = d.join("config");
        std::fs::write(
            &c,
            "[remote \"origin\"]\n\turl = https://example.invalid/x/y\n",
        )
        .unwrap();
        assert_eq!(
            read_remote_config(&c).unwrap(),
            "https://example.invalid/x/y"
        );
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn frontmatter_name_and_description() {
        let d = temp_dir("skill");
        let f = d.join("SKILL.md");
        std::fs::write(
            &f,
            "---\nname: mi-skill\ndescription: \"Hace algo\"\n---\n# doc\n",
        )
        .unwrap();
        assert_eq!(read_frontmatter_field(&f, "name").unwrap(), "mi-skill");
        assert_eq!(
            read_frontmatter_field(&f, "description").unwrap(),
            "Hace algo"
        );
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn frontmatter_block_description() {
        let d = temp_dir("skill-block");
        let f = d.join("SKILL.md");
        std::fs::write(
            &f,
            "---\nname: bloque\ndescription: >-\n  Primera línea\n  segunda línea\n---\n# doc\n",
        )
        .unwrap();
        assert_eq!(
            read_frontmatter_field(&f, "description").unwrap(),
            "Primera línea segunda línea"
        );
        std::fs::write(
            &f,
            "---\nname: literal\ndescription: |\n  Primera\n  segunda\nother: valor\n---\n",
        )
        .unwrap();
        assert_eq!(
            read_frontmatter_field(&f, "description").unwrap(),
            "Primera segunda"
        );
        assert_eq!(read_frontmatter_field(&f, "other").unwrap(), "valor");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn detects_linked_worktree_gitdir() {
        let d = temp_dir("linked");
        let real_git = d.join("repo/.git/worktrees/linked");
        std::fs::create_dir_all(&real_git).unwrap();
        std::fs::write(real_git.join("HEAD"), "ref: refs/heads/topic\n").unwrap();
        let worktree = d.join("linked");
        std::fs::create_dir_all(&worktree).unwrap();
        std::fs::write(
            worktree.join(".git"),
            "gitdir: ../repo/.git/worktrees/linked\n",
        )
        .unwrap();
        let found = git_dir_for(&worktree).unwrap();
        assert_eq!(read_branch(&found.join("HEAD")), "topic");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn doctor_git_identity_distinguishes_shared_worktree_from_same_basename() {
        let d = temp_dir("doctor-git-identity");
        let main = d.join("one/demo");
        let linked = d.join("one/demo-topic");
        let other = d.join("two/demo");
        std::fs::create_dir_all(main.join(".git")).unwrap();
        std::fs::write(main.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        let linked_git = main.join(".git/worktrees/topic");
        std::fs::create_dir_all(&linked_git).unwrap();
        std::fs::write(linked_git.join("HEAD"), "ref: refs/heads/topic\n").unwrap();
        std::fs::write(linked_git.join("commondir"), "../..\n").unwrap();
        std::fs::create_dir_all(&linked).unwrap();
        std::fs::write(linked.join(".git"), "gitdir: ../demo/.git/worktrees/topic\n").unwrap();
        std::fs::create_dir_all(other.join(".git")).unwrap();
        std::fs::write(other.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        assert_eq!(main.file_name(), other.file_name());
        assert_eq!(git_common_dir_for_workspace(&main), git_common_dir_for_workspace(&linked));
        assert_ne!(git_common_dir_for_workspace(&main), git_common_dir_for_workspace(&other));
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn parses_worktree_porcelain() {
        let raw = "worktree /repos/demo\n\
                   HEAD 0123456789abcdef0123\n\
                   branch refs/heads/main\n\
                   \n\
                   worktree /repos/demo-topic\n\
                   HEAD fedcba9876543210fedc\n\
                   branch refs/heads/topic/x\n\
                   locked reason\n\
                   \n\
                   worktree /repos/bare.git\n\
                   HEAD 00000000000000000000\n\
                   bare\n";
        let parsed = parse_worktree_list(raw);
        assert_eq!(parsed.len(), 3);
        assert!(parsed[0].is_main);
        assert_eq!(parsed[0].branch.as_deref(), Some("main"));
        assert_eq!(parsed[0].head.as_deref(), Some("0123456789ab"));
        assert_eq!(parsed[1].branch.as_deref(), Some("topic/x"));
        assert!(parsed[1].locked);
        assert!(!parsed[1].is_main);
        assert!(parsed[2].bare);
        assert_eq!(parsed[2].branch, None);
    }

    #[test]
    fn stack_uses_project_markers() {
        let d = temp_dir("stack");
        std::fs::write(d.join("Cargo.toml"), "[package]\n").unwrap();
        std::fs::write(d.join("package.json"), "{}").unwrap();
        let stack = detect_stack(&d);
        assert!(stack.contains(&"Rust".to_owned()));
        assert!(stack.contains(&"Node".to_owned()));
        std::fs::remove_dir_all(&d).ok();
    }
}
