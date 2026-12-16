//! Context Resolver: manifiesto determinístico (sin invocar al modelo ni tocar configs globales).
use crate::config::{self, Config, McpPolicy, SkillMode};
use crate::mcp::configured_names;
use crate::registry::{scan_skills, scan_workspaces, Skill, Workspace};
use crate::runtime::RuntimeKind;
use crate::session::now_ms;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Complexity {
    Fast,
    Standard,
    Deep,
}

impl std::fmt::Display for Complexity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Fast => "fast",
            Self::Standard => "standard",
            Self::Deep => "deep",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Profile {
    Development,
    Review,
    Debug,
    Deploy,
    Infrastructure,
}

impl std::fmt::Display for Profile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Development => "development",
            Self::Review => "review",
            Self::Debug => "debug",
            Self::Deploy => "deploy",
            Self::Infrastructure => "infrastructure",
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SelectedSkill {
    pub skill: String,
    pub resolved: String,
    pub role: String,
    pub available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillSelection {
    pub required: Vec<SelectedSkill>,
    pub optional: Vec<String>,
    pub disabled: Vec<String>,
    pub pending_review: Vec<String>,
    pub detected_total: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpSelection {
    pub configured: Vec<String>,
    pub base: Vec<String>,
    pub on_demand: Vec<String>,
    pub disabled: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InfrastructureRef {
    pub skill: String,
    pub workspace: Option<String>,
    pub role: String,
    pub available: bool,
    pub requires_explicit_authorization: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Authorization {
    pub remote_operations: bool,
    pub production_changes: bool,
    pub requires_explicit_approval: bool,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EffectiveConfiguration {
    pub config_path: PathBuf,
    pub state_dir: PathBuf,
    pub runtime_config: Option<PathBuf>,
    pub global_config_modified: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextManifest {
    pub schema: String,
    pub generated_at_ms: u64,
    pub workspace: Workspace,
    pub runtime: String,
    pub task: Option<String>,
    pub complexity: Complexity,
    pub profile: Profile,
    pub working_directory: PathBuf,
    pub instructions: Vec<String>,
    pub skills: SkillSelection,
    pub mcp_servers: McpSelection,
    pub infrastructure: Vec<InfrastructureRef>,
    pub authorization: Authorization,
    pub effective_configuration: EffectiveConfiguration,
}

fn find_skill<'a>(skills: &'a [Skill], requested: &str) -> Option<&'a Skill> {
    skills.iter().find(|skill| {
        skill.dir_name.eq_ignore_ascii_case(requested) || skill.name.eq_ignore_ascii_case(requested)
    })
}

pub(crate) fn assignment_matches(workspace: &Workspace, target: Option<&str>) -> bool {
    let Some(target) = target else {
        return false;
    };
    workspace.name.eq_ignore_ascii_case(target)
        || workspace
            .alias
            .as_deref()
            .is_some_and(|alias| alias.eq_ignore_ascii_case(target))
}

fn join_or_none(items: &[String]) -> String {
    if items.is_empty() {
        "ninguno".to_owned()
    } else {
        items.join(", ")
    }
}

fn runtime_config_path(cfg: &Config, runtime: RuntimeKind) -> Option<PathBuf> {
    match runtime {
        RuntimeKind::Opencode => Some(cfg.opencode_config_path()),
        RuntimeKind::Codex => Some(cfg.codex_config_path()),
        RuntimeKind::Hermes => None,
    }
}

/// Resuelve el manifiesto de contexto para un workspace existente.
pub fn resolve_context(
    cfg: &Config,
    workspace_name: &str,
    runtime: RuntimeKind,
    task: Option<String>,
    complexity: Complexity,
    profile: Profile,
) -> Result<ContextManifest> {
    let workspaces = scan_workspaces(cfg)?;
    let workspace = workspaces
        .into_iter()
        .find(|ws| {
            ws.name.eq_ignore_ascii_case(workspace_name)
                || ws
                    .alias
                    .as_deref()
                    .is_some_and(|alias| alias.eq_ignore_ascii_case(workspace_name))
        })
        .with_context(|| format!("workspace no encontrado: {workspace_name}"))?;

    let skills = scan_skills(cfg)?;
    let mut required = vec![];
    let mut required_dirs = BTreeSet::new();
    let mut disabled_skills = vec![];
    let mut disabled_dirs = BTreeSet::new();
    let mut infrastructure = vec![];

    for assignment in &cfg.assignments {
        let matched = find_skill(&skills, &assignment.skill);
        let applies = assignment_matches(&workspace, assignment.workspace.as_deref());
        if applies {
            match assignment.mode {
                SkillMode::Required => {
                    let resolved = matched
                        .map(|skill| skill.name.clone())
                        .unwrap_or_else(|| assignment.skill.clone());
                    if let Some(skill) = matched {
                        required_dirs.insert(skill.dir_name.clone());
                    }
                    required.push(SelectedSkill {
                        skill: assignment.skill.clone(),
                        resolved,
                        role: assignment.role.clone(),
                        available: matched.is_some(),
                    });
                }
                SkillMode::OnDemand => {}
                SkillMode::Disabled => {
                    if let Some(skill) = matched {
                        disabled_dirs.insert(skill.dir_name.clone());
                        disabled_skills.push(skill.name.clone());
                    } else {
                        disabled_skills.push(assignment.skill.clone());
                    }
                }
            }
        }
        if assignment.infrastructure
            && assignment.mode != SkillMode::Disabled
            && (applies || assignment.workspace.is_none())
            && !infrastructure
                .iter()
                .any(|item: &InfrastructureRef| item.skill.eq_ignore_ascii_case(&assignment.skill))
        {
            infrastructure.push(InfrastructureRef {
                skill: assignment.skill.clone(),
                workspace: assignment.workspace.clone(),
                role: assignment.role.clone(),
                available: matched.is_some(),
                requires_explicit_authorization: true,
            });
        }
    }

    let optional: Vec<String> = skills
        .iter()
        .filter(|skill| {
            !required_dirs.contains(&skill.dir_name) && !disabled_dirs.contains(&skill.dir_name)
        })
        .map(|skill| skill.name.clone())
        .collect();
    let pending_review = cfg
        .pending_skill_review
        .iter()
        .filter(|name| find_skill(&skills, name).is_some())
        .cloned()
        .collect();

    let configured = configured_names(cfg)?;
    let mut policies: BTreeMap<String, McpPolicy> = BTreeMap::new();
    for name in &configured {
        policies.insert(name.clone(), McpPolicy::OnDemand);
    }
    for (name, policy) in &cfg.mcp_policies {
        policies.insert(name.clone(), *policy);
    }
    let mut base = vec![];
    let mut on_demand = vec![];
    let mut disabled = vec![];
    for (name, policy) in &policies {
        match policy {
            McpPolicy::Base => base.push(name.clone()),
            McpPolicy::OnDemand => on_demand.push(name.clone()),
            McpPolicy::Disabled => disabled.push(name.clone()),
        }
    }

    let task = task.and_then(|value| {
        let trimmed = value.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    });
    let requires_explicit_approval = matches!(profile, Profile::Deploy | Profile::Infrastructure);
    let mut instructions = vec![
        format!(
            "Trabajar dentro del workspace {} ({}).",
            workspace.name,
            workspace.path.display()
        ),
        format!("Runtime: {runtime}; perfil operativo: {profile}; complejidad: {complexity}."),
    ];
    if let Some(task) = &task {
        instructions.push(format!("Tarea: {task}."));
    }
    if required.is_empty() {
        instructions.push("Sin skills requeridas asignadas a este workspace.".to_owned());
    } else {
        instructions.push(format!(
            "Skills requeridas: {}.",
            join_or_none(
                &required
                    .iter()
                    .map(|skill| skill.resolved.clone())
                    .collect::<Vec<_>>()
            )
        ));
    }
    instructions.push(format!("MCPs declarados base: {}.", join_or_none(&base)));
    instructions.push(format!(
        "MCPs bajo demanda: {} (activar solo cuando la tarea lo requiera).",
        join_or_none(&on_demand)
    ));
    if !disabled.is_empty() {
        instructions.push(format!("MCPs deshabilitados: {}.", join_or_none(&disabled)));
    }
    if requires_explicit_approval {
        instructions.push(
            "Perfil sensible: no ejecutar deploys, cambios productivos ni operaciones remotas sin autorización explícita."
                .to_owned(),
        );
    } else {
        instructions.push(
            "No ejecutar operaciones remotas o productivas sin autorización explícita.".to_owned(),
        );
    }
    instructions.push(
        "No almacenar credenciales ni modificar configuraciones globales de terceros.".to_owned(),
    );

    Ok(ContextManifest {
        schema: "wsx.context/v1".to_owned(),
        generated_at_ms: now_ms(),
        workspace: workspace.clone(),
        runtime: runtime.to_string(),
        task,
        complexity,
        profile,
        working_directory: workspace.path,
        instructions,
        skills: SkillSelection {
            required,
            optional,
            disabled: disabled_skills,
            pending_review,
            detected_total: skills.len(),
        },
        mcp_servers: McpSelection {
            configured,
            base,
            on_demand,
            disabled,
        },
        infrastructure,
        authorization: Authorization {
            remote_operations: false,
            production_changes: false,
            requires_explicit_approval,
            note: "El manifiesto no autoriza operaciones remotas ni cambios productivos."
                .to_owned(),
        },
        effective_configuration: EffectiveConfiguration {
            config_path: config::config_path(),
            state_dir: cfg.state_dir.clone(),
            runtime_config: runtime_config_path(cfg, runtime),
            global_config_modified: false,
        },
    })
}

/// Guarda el manifiesto en state_dir/contexts con reemplazo mediante archivo temporal.
pub fn persist_manifest(state_dir: &Path, manifest: &ContextManifest) -> Result<PathBuf> {
    let contexts_dir = state_dir.join("contexts");
    std::fs::create_dir_all(&contexts_dir)
        .with_context(|| format!("no se pudo crear {}", contexts_dir.display()))?;
    let safe_name: String = manifest
        .workspace
        .name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let path = contexts_dir.join(format!("{safe_name}.json"));
    let json = serde_json::to_string_pretty(manifest)?;
    let tmp = contexts_dir.join(format!(".{safe_name}.json.tmp-{}", std::process::id()));
    std::fs::write(&tmp, json).with_context(|| format!("no se pudo escribir {}", tmp.display()))?;
    if let Err(err) = std::fs::rename(&tmp, &path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(err).with_context(|| format!("no se pudo guardar {}", path.display()));
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn temp_root(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "wsx-context-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ))
    }

    #[test]
    fn builds_context_with_assignments_and_policies() {
        let root = temp_root("resolve");
        let repo = root.join("demo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::write(repo.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        let skills_dir = root.join("skills");
        let skill = skills_dir.join("demo-skill");
        std::fs::create_dir_all(&skill).unwrap();
        std::fs::write(
            skill.join("SKILL.md"),
            "---\nname: demo-resolved\ndescription: Demo\n---\n",
        )
        .unwrap();
        let state_dir = root.join("state");
        let mut policies = BTreeMap::new();
        policies.insert("context7".to_owned(), McpPolicy::Base);
        policies.insert("playwright".to_owned(), McpPolicy::OnDemand);
        let cfg = Config {
            root: root.clone(),
            skills_dir,
            state_dir: state_dir.clone(),
            opencode_config: Some(root.join("missing-opencode.json")),
            codex_config: None,
            aliases: BTreeMap::from([("demo".to_owned(), "DemoAlias".to_owned())]),
            mcp_policies: policies,
            assignments: vec![crate::config::Assignment {
                skill: "demo-skill".to_owned(),
                workspace: Some("DemoAlias".to_owned()),
                role: "testing".to_owned(),
                infrastructure: false,
                note: String::new(),
                mode: crate::config::SkillMode::Required,
            }],
            pending_skill_review: vec![],
            favorites: vec![],
            default_runtime: None,
            preferences: crate::config::UiPreferences::default(),
        };
        let manifest = resolve_context(
            &cfg,
            "demo",
            RuntimeKind::Opencode,
            Some("tarea de prueba".to_owned()),
            Complexity::Deep,
            Profile::Deploy,
        )
        .unwrap();
        assert_eq!(manifest.skills.required.len(), 1);
        assert_eq!(manifest.skills.required[0].resolved, "demo-resolved");
        assert!(manifest.skills.required[0].available);
        assert_eq!(manifest.mcp_servers.base, vec!["context7"]);
        assert_eq!(manifest.mcp_servers.on_demand, vec!["playwright"]);
        assert!(!manifest.authorization.remote_operations);
        assert!(manifest.authorization.requires_explicit_approval);
        assert!(manifest
            .instructions
            .iter()
            .any(|i| i.contains("autorización explícita")));
        let persisted = persist_manifest(&state_dir, &manifest).unwrap();
        assert!(persisted.is_file());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn skill_modes_filter_required_optional_and_disabled() {
        let root = temp_root("modes");
        let repo = root.join("demo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::write(repo.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        let skills_dir = root.join("skills");
        for dir in ["needed", "lazy", "blocked"] {
            let skill = skills_dir.join(dir);
            std::fs::create_dir_all(&skill).unwrap();
            std::fs::write(
                skill.join("SKILL.md"),
                format!("---\nname: {dir}\ndescription: x\n---\n"),
            )
            .unwrap();
        }
        let cfg = Config {
            root: root.clone(),
            skills_dir,
            state_dir: root.join("state"),
            opencode_config: Some(root.join("missing-opencode.json")),
            assignments: vec![
            crate::config::Assignment {
                skill: "needed".to_owned(),
                workspace: Some("demo".to_owned()),
                role: String::new(),
                infrastructure: false,
                note: String::new(),
                mode: SkillMode::Required,
            },
            crate::config::Assignment {
                skill: "lazy".to_owned(),
                workspace: Some("demo".to_owned()),
                role: String::new(),
                infrastructure: false,
                note: String::new(),
                mode: SkillMode::OnDemand,
            },
            crate::config::Assignment {
                skill: "blocked".to_owned(),
                workspace: Some("demo".to_owned()),
                role: String::new(),
                infrastructure: false,
                note: String::new(),
                mode: SkillMode::Disabled,
            },
            ],
            ..Config::default()
        };
        let manifest = resolve_context(
            &cfg,
            "demo",
            RuntimeKind::Opencode,
            None,
            Complexity::Standard,
            Profile::Development,
        )
        .unwrap();
        assert_eq!(
            manifest
                .skills
                .required
                .iter()
                .map(|skill| skill.skill.as_str())
                .collect::<Vec<_>>(),
            vec!["needed"]
        );
        assert!(manifest.skills.optional.contains(&"lazy".to_owned()));
        assert!(!manifest.skills.optional.contains(&"blocked".to_owned()));
        assert_eq!(manifest.skills.disabled, vec!["blocked".to_owned()]);
        std::fs::remove_dir_all(&root).ok();
    }
}
