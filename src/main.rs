//! WSX — Agentic Workspace Manager (Fase A: Registry + CLI básica).
//! ponytail: un solo binario, sin abstracciones; los adapters/MCP/GUI llegan en Fase B/C.

mod config;
mod registry;

use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "wsx",
    about = "Agentic Workspace Manager — deterministic orchestration"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Lista workspaces detectados (scan Git bajo el root configurado)
    List,
    /// Estado del entorno: toolchain, repos, skills, mcps
    Status,
    /// Diagnóstico verificable (sin secretos)
    Doctor,
    /// Operaciones de skills
    Skills {
        #[command(subcommand)]
        cmd: SkillsCmd,
    },
    /// Stubs de fases siguientes (no simulan integración)
    Mcp,
    Runtimes,
    Go {
        workspace: String,
    },
    Context {
        workspace: String,
        #[arg(long)]
        json: bool,
    },
    Launch {
        workspace: String,
        #[arg(long, default_value = "opencode")]
        agent: String,
    },
    Gui,
}

#[derive(Subcommand)]
enum SkillsCmd {
    List,
    Show { skill: String },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let cfg = config::load()?;
    match cli.cmd {
        Cmd::List => {
            for ws in registry::scan_workspaces(&cfg)? {
                println!(
                    "{:<28} {:<24} {:<8} {}",
                    ws.name,
                    ws.branch,
                    if ws.dirty { "dirty" } else { "clean" },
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
                        "name: {}\ndir: {}\nfile: {}",
                        s.name,
                        s.dir_name,
                        s.file.display()
                    ),
                    None => println!("skill no encontrada: {skill}"),
                }
            }
        },
        Cmd::Mcp
        | Cmd::Runtimes
        | Cmd::Go { .. }
        | Cmd::Context { .. }
        | Cmd::Launch { .. }
        | Cmd::Gui => {
            println!("pendiente Fase B/C: ver odd/tasks/wsx.md");
        }
    }
    Ok(())
}
