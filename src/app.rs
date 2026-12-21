// WSX — Agentic Workspace Manager: CLI determinística sobre herramientas existentes.
mod config;
mod context;
mod engram;
mod gui;
mod mcp;
mod memory;
mod registry;
mod runtime;
mod session;

use anyhow::Result;
use clap::{Parser, Subcommand};
use context::{Complexity, ContextManifest, Profile};
use runtime::RuntimeKind;
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "wsx",
    version,
    about = "Agentic Workspace Manager — orquestación determinística local"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Lista workspaces detectados (scan Git bajo el root configurado)
    List,
    /// Estado del entorno: toolchain, repos, skills, config
    Status,
    /// Diagnóstico verificable (sin secretos)
    Doctor,
    /// Operaciones de skills
    Skills {
        #[command(subcommand)]
        cmd: SkillsCmd,
    },
    /// Registro y estado de servidores MCP
    Mcp {
        #[command(subcommand)]
        cmd: McpCmd,
    },
    /// Runtimes de agentes detectados
    Runtimes {
        #[command(subcommand)]
        cmd: RuntimesCmd,
    },
    /// Abre una terminal nueva en el workspace
    Go {
        workspace: String,
        /// Imprime la ruta del workspace sin abrir terminal
        #[arg(long)]
        print: bool,
    },
    /// Resuelve y muestra el manifiesto de contexto del workspace
    Context {
        workspace: String,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        task: Option<String>,
        #[arg(long, value_enum, default_value = "standard")]
        complexity: Complexity,
        #[arg(long, value_enum, default_value = "development")]
        profile: Profile,
        #[arg(long, value_enum, default_value = "opencode")]
        runtime: RuntimeKind,
        /// Directorio efectivo: worktree real del workspace (sin crear ni modificar worktrees)
        #[arg(long)]
        worktree: Option<PathBuf>,
    },
    /// Lanza el runtime en una consola nueva, con manifiesto de contexto persistido
    Launch {
        workspace: String,
        #[arg(long, default_value = "opencode")]
        agent: String,
        #[arg(long)]
        task: Option<String>,
        #[arg(long, value_enum, default_value = "standard")]
        complexity: Complexity,
        #[arg(long, value_enum, default_value = "development")]
        profile: Profile,
        /// Directorio efectivo: worktree real del workspace (sin crear ni modificar worktrees)
        #[arg(long)]
        worktree: Option<PathBuf>,
    },
    /// Historial liviano de lanzamientos
    Sessions {
        #[command(subcommand)]
        cmd: SessionsCmd,
    },
    /// Consultas de memoria Engram (solo lectura)
    Memory {
        #[command(subcommand)]
        cmd: MemoryCmd,
    },
    /// Snapshot del tablero sin GUI
    Board {
        #[arg(long)]
        json: bool,
        #[arg(long)]
        metadata_only: bool,
    },
    /// Interfaz gráfica nativa
    Gui,
}

#[derive(Subcommand)]
enum MemoryCmd {
    Status {
        #[arg(long)]
        json: bool,
        #[arg(long)]
        metadata_only: bool,
    },
    Projects {
        #[arg(long)]
        json: bool,
        #[arg(long)]
        metadata_only: bool,
    },
    Latest {
        workspace: String,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        metadata_only: bool,
    },
    History {
        workspace: String,
        #[arg(long, default_value_t = 5)]
        limit: usize,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        metadata_only: bool,
    },
    Doctor {
        workspace: Option<String>,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum SkillsCmd {
    List,
    Show { skill: String },
}

#[derive(Subcommand)]
enum McpCmd {
    List {
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum RuntimesCmd {
    List {
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum SessionsCmd {
    List {
        #[arg(long, default_value_t = 20)]
        limit: usize,
        #[arg(long)]
        json: bool,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let cfg = config::load()?;
    match cli.cmd.unwrap_or(Cmd::Gui) {
        Cmd::List => {
            for ws in registry::scan_workspaces(&cfg)? {
                println!(
                    "{:<28} {:<24} {:<8} {:<8} {}",
                    ws.name,
                    ws.branch,
                    if ws.dirty { "dirty" } else { "clean" },
                    ws.stack.join(","),
                    ws.remote.unwrap_or_default()
                );
            }
        }
        Cmd::Status => {
            let wss = registry::scan_workspaces(&cfg)?;
            let skills = registry::scan_skills(&cfg)?;
            println!("workspaces: {}", wss.len());
            println!("skills: {}", skills.len());
            println!("root: {}", cfg.root.display());
            println!("state: {}", cfg.state_dir.display());
            println!("config: {}", config::config_path().display());
            println!("rustc: {}", env!("RUSTC_VERSION"));
        }
        Cmd::Doctor => print!("{}", registry::doctor(&cfg)?),
        Cmd::Skills { cmd } => match cmd {
            SkillsCmd::List => {
                for s in registry::scan_skills(&cfg)? {
                    println!("{:<36} {}", s.dir_name, s.name);
                }
            }
            SkillsCmd::Show { skill } => {
                let found = registry::scan_skills(&cfg)?
                    .into_iter()
                    .find(|s| s.dir_name == skill || s.name == skill);
                match found {
                    Some(s) => println!(
                        "name: {}\ndir: {}\nfile: {}\ndescription: {}",
                        s.name,
                        s.dir_name,
                        s.file.display(),
                        s.description.as_deref().unwrap_or("-")
                    ),
                    None => println!("skill no encontrada: {skill}"),
                }
            }
        },
        Cmd::Mcp { cmd } => match cmd {
            McpCmd::List { json } => {
                let infos = mcp::detect_mcps(&cfg, true)?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&infos)?);
                } else {
                    println!(
                        "{:<18} {:<10} {:<8} {:<11} {:<11} DETAIL",
                        "NAME", "CONFIGURED", "ENABLED", "POLICY", "STATUS"
                    );
                    for info in infos {
                        println!(
                            "{:<18} {:<10} {:<8} {:<11} {:<11} {}",
                            info.name,
                            if info.configured { "yes" } else { "no" },
                            if info.effective_enabled { "yes" } else { "no" },
                            info.policy.to_string(),
                            info.status.to_string(),
                            info.detail
                        );
                    }
                }
            }
        },
        Cmd::Runtimes { cmd } => match cmd {
            RuntimesCmd::List { json } => {
                let infos = runtime::detect_runtimes();
                if json {
                    println!("{}", serde_json::to_string_pretty(&infos)?);
                } else {
                    println!(
                        "{:<8} {:<10} {:<9} {:<28} EXECUTABLE",
                        "PRIORITY", "RUNTIME", "AVAILABLE", "VERSION"
                    );
                    for info in infos {
                        println!(
                            "{:<8} {:<10} {:<9} {:<28} {}",
                            info.priority,
                            info.runtime.to_string(),
                            if info.available { "yes" } else { "no" },
                            info.version.as_deref().unwrap_or("-"),
                            info.executable
                                .as_deref()
                                .map(|p| p.display().to_string())
                                .unwrap_or_else(|| "-".to_owned())
                        );
                    }
                }
            }
        },
        Cmd::Go { workspace, print } => {
            let ws = registry::find_workspace(&cfg, &workspace)
                .ok_or_else(|| anyhow::anyhow!("workspace no encontrado: {workspace}"))?;
            if print {
                println!("{}", ws.path.display());
            } else {
                let pid = runtime::open_shell(&ws.path)?;
                println!(
                    "terminal abierta en {} ({}, pid {pid})",
                    ws.name,
                    ws.path.display()
                );
            }
        }
        Cmd::Context {
            workspace,
            json,
            task,
            complexity,
            profile,
            runtime,
            worktree,
        } => {
            let manifest = context::resolve_context_in(
                &cfg,
                &workspace,
                runtime,
                task,
                complexity,
                profile,
                worktree.as_deref(),
            )?;
            if json {
                println!("{}", serde_json::to_string_pretty(&manifest)?);
            } else {
                print_context_summary(&manifest);
            }
        }
        Cmd::Launch {
            workspace,
            agent,
            task,
            complexity,
            profile,
            worktree,
        } => {
            let runtime_kind = runtime::resolve_runtime_name(&agent)?;
            let ws = registry::find_workspace(&cfg, &workspace)
                .ok_or_else(|| anyhow::anyhow!("workspace no encontrado: {workspace}"))?;
            let outcome = launch_workspace(
                &cfg,
                &ws.name,
                runtime_kind,
                task,
                complexity,
                profile,
                worktree.as_deref(),
            )?;
            println!(
                "lanzado {runtime_kind} en {} (pid {})",
                ws.path.display(),
                outcome.pid
            );
            println!("contexto: {}", outcome.manifest_path.display());
            println!("sesiones: {}", outcome.sessions_path.display());
        }
        Cmd::Sessions { cmd } => match cmd {
            SessionsCmd::List { limit, json } => {
                let all = session::list_sessions(&cfg.state_dir)?;
                let shown: Vec<_> = all.into_iter().take(limit).collect();
                if json {
                    println!("{}", serde_json::to_string_pretty(&shown)?);
                } else if shown.is_empty() {
                    println!("sin sesiones registradas");
                } else {
                    for item in shown {
                        let task = item.task.as_deref().unwrap_or("-");
                        println!(
                            "{}  {:<24} {:<10} {:<14} {:<9} {}",
                            session::format_timestamp(item.timestamp_ms),
                            item.workspace,
                            item.runtime,
                            item.profile,
                            item.complexity,
                            task
                        );
                    }
                }
            }
        },
        Cmd::Memory { cmd } => memory::cli_memory(&cfg, cmd)?,
        Cmd::Board {
            json,
            metadata_only,
        } => memory::cli_board(&cfg, json, metadata_only)?,
        Cmd::Gui => {
            gui::run(cfg)?;
        }
    }
    Ok(())
}

pub(crate) struct LaunchOutcome {
    pub pid: u32,
    pub manifest_path: PathBuf,
    pub sessions_path: PathBuf,
}

pub(crate) fn launch_workspace(
    cfg: &config::Config,
    workspace: &str,
    runtime_kind: RuntimeKind,
    task: Option<String>,
    complexity: Complexity,
    profile: Profile,
    effective_dir: Option<&std::path::Path>,
) -> Result<LaunchOutcome> {
    let ws = registry::find_workspace(cfg, workspace)
        .ok_or_else(|| anyhow::anyhow!("workspace no encontrado: {workspace}"))?;
    let manifest = context::resolve_context_in(
        cfg,
        &ws.name,
        runtime_kind,
        task,
        complexity,
        profile,
        effective_dir,
    )?;
    let manifest_path = context::persist_manifest(&cfg.state_dir, &manifest)?;
    let executable = runtime::executable_for(runtime_kind)
        .ok_or_else(|| anyhow::anyhow!("runtime no disponible en PATH: {runtime_kind}"))?;

    let manifest_value = manifest_path.to_string_lossy().into_owned();
    let profile_value = profile.to_string();
    let complexity_value = complexity.to_string();
    let effective_value = manifest.working_directory.to_string_lossy().into_owned();
    let mut envs: Vec<(&str, &str)> = vec![
        ("WSX_CONTEXT_MANIFEST", manifest_value.as_str()),
        ("WSX_WORKSPACE", ws.name.as_str()),
        ("WSX_PROFILE", profile_value.as_str()),
        ("WSX_COMPLEXITY", complexity_value.as_str()),
        ("WSX_EFFECTIVE_DIR", effective_value.as_str()),
    ];
    if let Some(task) = manifest.task.as_deref() {
        envs.push(("WSX_TASK", task));
    }

    // Mecanismo real por runtime (verificado contra --help de cada CLI instalada):
    // - OpenCode: `--prompt <inicial>` + config de sesión vía OPENCODE_CONFIG.
    // - Codex: prompt como argumento posicional del CLI interactivo.
    // - Hermes: sin entrega de prompt (semántica de -z no verificada); solo manifiesto.
    let mut owned_args: Vec<String> = vec![];
    let mut session_config_value: Option<String> = None;
    match runtime_kind {
        RuntimeKind::Opencode => {
            if !manifest.initial_prompt.is_empty() {
                owned_args.push("--prompt".to_owned());
                owned_args.push(manifest.initial_prompt.clone());
            }
            if let Some(path) = context::persist_opencode_session_config(&cfg.state_dir, &manifest)?
            {
                session_config_value = Some(path.to_string_lossy().into_owned());
            }
        }
        RuntimeKind::Codex => {
            if !manifest.initial_prompt.is_empty() {
                owned_args.push(manifest.initial_prompt.clone());
            }
        }
        RuntimeKind::Hermes => {}
    }
    if let Some(value) = session_config_value.as_deref() {
        envs.push(("OPENCODE_CONFIG", value));
    }
    let args: Vec<&str> = owned_args.iter().map(String::as_str).collect();

    let pid =
        runtime::spawn_in_new_console(&executable, &args, &manifest.working_directory, &envs)?;
    let record = session::SessionRecord {
        timestamp_ms: session::now_ms(),
        workspace: ws.name.clone(),
        workspace_path: ws.path.clone(),
        runtime: runtime_kind.to_string(),
        profile: profile.to_string(),
        complexity: complexity.to_string(),
        task: manifest.task.clone(),
        context_manifest: Some(manifest_path.clone()),
        pid: Some(pid),
        working_directory: manifest.worktree_path.clone(),
    };
    let sessions_path = session::append_session(&cfg.state_dir, &record)?;
    Ok(LaunchOutcome {
        pid,
        manifest_path,
        sessions_path,
    })
}

fn print_context_summary(manifest: &ContextManifest) {
    println!("workspace: {}", manifest.workspace.name);
    println!("path: {}", manifest.workspace.path.display());
    println!(
        "branch: {} ({})",
        manifest.workspace.branch,
        if manifest.workspace.dirty {
            "dirty"
        } else {
            "clean"
        }
    );
    if let Some(remote) = &manifest.workspace.remote {
        println!("remote: {remote}");
    }
    println!("runtime: {}", manifest.runtime);
    println!("memory protocol configured: {}", manifest.memory_protocol.configured);
    println!("memory delivery: {:?}", manifest.memory_protocol.delivery);
    println!("memory project identity verified: {}", manifest.memory_protocol.runtime_identity_verified);
    if let Some(project) = &manifest.memory_protocol.expected_project {
        println!("expected Engram project: {project}");
    }
    println!("record request: {:?}", manifest.memory_protocol.record_request);
    println!("agent confirmation: {:?}", manifest.memory_protocol.agent_confirmation);
    println!("independent verification: {:?}", manifest.memory_protocol.independent_verification);
    println!(
        "complexity: {} | profile: {}",
        manifest.complexity, manifest.profile
    );
    if let Some(task) = &manifest.task {
        println!("task: {task}");
    }
    println!("instructions:");
    for instruction in &manifest.instructions {
        println!("  - {instruction}");
    }
    println!(
        "skills required: {}",
        manifest
            .skills
            .required
            .iter()
            .map(|skill| {
                format!(
                    "{}{}",
                    skill.resolved,
                    if skill.available { "" } else { " (missing)" }
                )
            })
            .collect::<Vec<_>>()
            .join(", ")
    );
    println!("skills optional: {}", manifest.skills.optional.join(", "));
    if !manifest.skills.disabled.is_empty() {
        println!("skills disabled: {}", manifest.skills.disabled.join(", "));
    }
    println!(
        "skills pending review: {}",
        manifest.skills.pending_review.join(", ")
    );
    println!(
        "mcp configured: {}",
        manifest.mcp_servers.configured.join(", ")
    );
    println!("mcp base: {}", manifest.mcp_servers.base.join(", "));
    println!(
        "mcp on-demand: {}",
        manifest.mcp_servers.on_demand.join(", ")
    );
    if !manifest.mcp_servers.disabled.is_empty() {
        println!("mcp disabled: {}", manifest.mcp_servers.disabled.join(", "));
    }
    if !manifest.infrastructure.is_empty() {
        println!("infrastructure resources:");
        for item in &manifest.infrastructure {
            println!("  - {} ({})", item.skill, item.role);
        }
    }
    println!(
        "authorization: remote={} production={} explicit_approval_required={}",
        manifest.authorization.remote_operations,
        manifest.authorization.production_changes,
        manifest.authorization.requires_explicit_approval
    );
    println!(
        "config: {}",
        manifest.effective_configuration.config_path.display()
    );
    if let Some(runtime_config) = &manifest.effective_configuration.runtime_config {
        println!("runtime config: {}", runtime_config.display());
    }
    println!(
        "global config modified: {}",
        manifest.effective_configuration.global_config_modified
    );
}
