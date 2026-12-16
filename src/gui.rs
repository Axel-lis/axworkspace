//! GUI nativa (egui + eframe): vistas de solo lectura y acciones reales sobre el núcleo CLI.
use crate::config::{self, Config};
use crate::context::{self, Complexity, Profile};
use crate::mcp::{self, McpInfo, McpStatus};
use crate::registry::{self, Skill, Workspace};
use crate::runtime::{self, RuntimeInfo, RuntimeKind};
use crate::session::{self, SessionRecord};
use anyhow::Result;
use eframe::egui::{self, Color32, RichText};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::Duration;

const OK_COLOR: Color32 = Color32::from_rgb(84, 196, 126);
const ERR_COLOR: Color32 = Color32::from_rgb(232, 98, 98);
const WARN_COLOR: Color32 = Color32::from_rgb(230, 178, 76);
const MUTED_COLOR: Color32 = Color32::from_rgb(158, 166, 176);

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Workspaces,
    Skills,
    Mcps,
    Runtimes,
    Sessions,
    Diagnostics,
    Settings,
}

impl View {
    const ALL: [Self; 7] = [
        Self::Workspaces,
        Self::Skills,
        Self::Mcps,
        Self::Runtimes,
        Self::Sessions,
        Self::Diagnostics,
        Self::Settings,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Workspaces => "Workspaces",
            Self::Skills => "Skills",
            Self::Mcps => "MCPs",
            Self::Runtimes => "Runtimes",
            Self::Sessions => "Sesiones",
            Self::Diagnostics => "Diagnóstico",
            Self::Settings => "Configuración",
        }
    }

    fn subtitle(self) -> &'static str {
        match self {
            Self::Workspaces => "Repositorios Git detectados bajo el root configurado, con acción de terminal y lanzamiento.",
            Self::Skills => "Skills reales con frontmatter válido en el directorio configurado.",
            Self::Mcps => "Estado verificado contra el runtime; un servidor desconectado se muestra como error.",
            Self::Runtimes => "Agentes locales detectados y su prioridad de lanzamiento.",
            Self::Sessions => "Historial liviano de lanzamientos con manifiesto de contexto.",
            Self::Diagnostics => "Salida verificable de doctor, sin secretos.",
            Self::Settings => "Configuración activa y políticas. Los cambios se editan en config.toml.",
        }
    }
}

struct CoreData {
    workspaces: Vec<Workspace>,
    skills: Vec<Skill>,
    sessions: Vec<SessionRecord>,
}

#[derive(Clone, PartialEq, Eq)]
struct LaunchRequest {
    workspace: String,
    runtime: RuntimeKind,
    complexity: Complexity,
    profile: Profile,
    task: Option<String>,
}

struct ContextPreview {
    workspace: String,
    runtime: String,
    complexity: String,
    profile: String,
    json: String,
}

enum Action {
    SetView(View),
    SelectWorkspace(String),
    SelectSkill(String),
    RefreshAll,
    RefreshMcp,
    RefreshRuntimes,
    RefreshSessions,
    RefreshDoctor,
    ReloadConfig,
    Preview(LaunchRequest),
    Launch(LaunchRequest),
    OpenShell(String),
    OpenFolder(PathBuf),
    OpenFile(PathBuf),
}

enum PollState<T> {
    Pending,
    Done(T),
    Failed(String),
}

fn poll_slot<T>(slot: &mut Option<Receiver<std::result::Result<T, String>>>) -> PollState<T> {
    let Some(rx) = slot.take() else {
        return PollState::Pending;
    };
    match rx.try_recv() {
        Ok(Ok(value)) => PollState::Done(value),
        Ok(Err(error)) => PollState::Failed(error),
        Err(TryRecvError::Empty) => {
            *slot = Some(rx);
            PollState::Pending
        }
        Err(TryRecvError::Disconnected) => {
            PollState::Failed("el hilo terminó sin resultado".into())
        }
    }
}

struct GuiApp {
    cfg: Config,
    config_path: PathBuf,
    view: View,
    search: String,
    workspaces: Vec<Workspace>,
    skills: Vec<Skill>,
    mcps: Vec<McpInfo>,
    runtimes: Vec<RuntimeInfo>,
    sessions: Vec<SessionRecord>,
    doctor: Option<String>,
    core_error: Option<String>,
    mcp_error: Option<String>,
    sessions_error: Option<String>,
    doctor_error: Option<String>,
    selected_workspace: Option<String>,
    selected_skill: Option<String>,
    launch_runtime: RuntimeKind,
    launch_complexity: Complexity,
    launch_profile: Profile,
    launch_task: String,
    preview: Option<ContextPreview>,
    status: String,
    status_error: bool,
    core_rx: Option<Receiver<std::result::Result<CoreData, String>>>,
    mcp_rx: Option<Receiver<std::result::Result<Vec<McpInfo>, String>>>,
    runtimes_rx: Option<Receiver<std::result::Result<Vec<RuntimeInfo>, String>>>,
    sessions_rx: Option<Receiver<std::result::Result<Vec<SessionRecord>, String>>>,
    doctor_rx: Option<Receiver<std::result::Result<String, String>>>,
}

pub(crate) fn run(cfg: Config) -> Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([960.0, 620.0]),
        ..Default::default()
    };
    eframe::run_native(
        "WSX - Agentic Workspace Manager",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            Ok(Box::new(GuiApp::new(cfg)))
        }),
    )
    .map_err(|error| anyhow::anyhow!("no se pudo iniciar la GUI: {error}"))
}

impl GuiApp {
    fn new(cfg: Config) -> Self {
        let mut app = Self {
            cfg,
            config_path: config::config_path(),
            view: View::Workspaces,
            search: String::new(),
            workspaces: Vec::new(),
            skills: Vec::new(),
            mcps: Vec::new(),
            runtimes: Vec::new(),
            sessions: Vec::new(),
            doctor: None,
            core_error: None,
            mcp_error: None,
            sessions_error: None,
            doctor_error: None,
            selected_workspace: None,
            selected_skill: None,
            launch_runtime: RuntimeKind::Opencode,
            launch_complexity: Complexity::Standard,
            launch_profile: Profile::Development,
            launch_task: String::new(),
            preview: None,
            status: "Cargando discovery, MCPs, runtimes y diagnóstico...".into(),
            status_error: false,
            core_rx: None,
            mcp_rx: None,
            runtimes_rx: None,
            sessions_rx: None,
            doctor_rx: None,
        };
        app.spawn_core();
        app.spawn_mcps();
        app.spawn_runtimes();
        app
    }

    fn set_status(&mut self, message: impl Into<String>, is_error: bool) {
        self.status = message.into();
        self.status_error = is_error;
    }

    fn any_loading(&self) -> bool {
        self.core_rx.is_some()
            || self.mcp_rx.is_some()
            || self.runtimes_rx.is_some()
            || self.sessions_rx.is_some()
            || self.doctor_rx.is_some()
    }

    fn spawn_core(&mut self) {
        let cfg = self.cfg.clone();
        let (tx, rx) = mpsc::channel();
        let (doctor_tx, doctor_rx) = mpsc::channel();
        self.core_rx = Some(rx);
        self.doctor_rx = Some(doctor_rx);
        self.core_error = None;
        self.doctor_error = None;
        thread::spawn(move || {
            let result = (|| -> std::result::Result<CoreData, String> {
                let workspaces = registry::scan_workspaces(&cfg).map_err(|e| format!("{e:#}"))?;
                let skills = registry::scan_skills(&cfg).map_err(|e| format!("{e:#}"))?;
                let sessions =
                    session::list_sessions(&cfg.state_dir).map_err(|e| format!("{e:#}"))?;
                Ok(CoreData {
                    workspaces,
                    skills,
                    sessions,
                })
            })();
            match result {
                Ok(data) => {
                    let workspace_count = data.workspaces.len();
                    let skill_count = data.skills.len();
                    let _ = tx.send(Ok(data));
                    let _ = doctor_tx.send(
                        registry::doctor_with_counts(&cfg, workspace_count, skill_count)
                            .map_err(|e| format!("{e:#}")),
                    );
                }
                Err(error) => {
                    let _ = tx.send(Err(error.clone()));
                    let _ = doctor_tx
                        .send(Err(format!("no se pudo recolectar diagnóstico: {error}")));
                }
            }
        });
    }

    fn spawn_sessions(&mut self) {
        let state_dir = self.cfg.state_dir.clone();
        let (tx, rx) = mpsc::channel();
        self.sessions_rx = Some(rx);
        self.sessions_error = None;
        thread::spawn(move || {
            let _ = tx.send(session::list_sessions(&state_dir).map_err(|e| format!("{e:#}")));
        });
    }

    fn spawn_mcps(&mut self) {
        let cfg = self.cfg.clone();
        let (tx, rx) = mpsc::channel();
        self.mcp_rx = Some(rx);
        self.mcp_error = None;
        thread::spawn(move || {
            let _ = tx.send(mcp::detect_mcps(&cfg, true).map_err(|e| format!("{e:#}")));
        });
    }

    fn spawn_runtimes(&mut self) {
        let (tx, rx) = mpsc::channel();
        self.runtimes_rx = Some(rx);
        thread::spawn(move || {
            let _ = tx.send(Ok(runtime::detect_runtimes()));
        });
    }

    fn spawn_doctor(&mut self) {
        let cfg = self.cfg.clone();
        let workspace_count = self.workspaces.len();
        let skill_count = self.skills.len();
        let (tx, rx) = mpsc::channel();
        self.doctor_rx = Some(rx);
        self.doctor_error = None;
        thread::spawn(move || {
            let _ = tx.send(
                registry::doctor_with_counts(&cfg, workspace_count, skill_count)
                    .map_err(|e| format!("{e:#}")),
            );
        });
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let mut pending = false;

        match poll_slot(&mut self.core_rx) {
            PollState::Done(data) => {
                self.workspaces = data.workspaces;
                self.skills = data.skills;
                self.sessions = data.sessions;
                self.sessions_error = None;
                if self.selected_workspace.as_ref().is_none_or(|name| {
                    !self
                        .workspaces
                        .iter()
                        .any(|workspace| &workspace.name == name)
                }) {
                    self.selected_workspace = self.workspaces.first().map(|w| w.name.clone());
                }
                if self
                    .selected_skill
                    .as_ref()
                    .is_none_or(|name| !self.skills.iter().any(|skill| &skill.name == name))
                {
                    self.selected_skill = self.skills.first().map(|s| s.name.clone());
                }
                self.set_status(
                    format!(
                        "Discovery actualizado: {} workspaces, {} skills.",
                        self.workspaces.len(),
                        self.skills.len()
                    ),
                    false,
                );
            }
            PollState::Failed(error) => {
                self.core_error = Some(error);
                self.set_status("Error al actualizar workspaces/skills.", true);
            }
            PollState::Pending => {}
        }

        match poll_slot(&mut self.mcp_rx) {
            PollState::Done(infos) => {
                let connected = infos
                    .iter()
                    .filter(|info| info.status == McpStatus::Connected)
                    .count();
                let failed = infos
                    .iter()
                    .filter(|info| info.status == McpStatus::Error)
                    .count();
                self.mcps = infos;
                self.mcp_error = None;
                self.set_status(
                    format!("MCPs verificados: {connected} conectados, {failed} con error."),
                    false,
                );
            }
            PollState::Failed(error) => {
                self.mcp_error = Some(error);
                self.set_status("Error al probar MCPs.", true);
            }
            PollState::Pending => {}
        }

        match poll_slot(&mut self.runtimes_rx) {
            PollState::Done(infos) => self.runtimes = infos,
            PollState::Failed(error) => {
                self.set_status(format!("Error de runtimes: {error}"), true)
            }
            PollState::Pending => {}
        }

        match poll_slot(&mut self.sessions_rx) {
            PollState::Done(records) => {
                self.sessions = records;
                self.sessions_error = None;
            }
            PollState::Failed(error) => {
                self.sessions_error = Some(error);
                self.set_status("Error al leer sesiones.", true);
            }
            PollState::Pending => {}
        }

        match poll_slot(&mut self.doctor_rx) {
            PollState::Done(output) => {
                self.doctor = Some(output);
                self.doctor_error = None;
            }
            PollState::Failed(error) => {
                self.doctor_error = Some(error);
                self.set_status("Error en diagnóstico.", true);
            }
            PollState::Pending => {}
        }

        pending |= self.any_loading();
        if pending {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
    }

    fn handle_actions(&mut self, actions: Vec<Action>) {
        for action in actions {
            match action {
                Action::SetView(view) => {
                    self.view = view;
                    self.search.clear();
                }
                Action::SelectWorkspace(name) => {
                    if self.selected_workspace.as_deref() != Some(name.as_str()) {
                        self.selected_workspace = Some(name);
                        self.launch_task.clear();
                        self.preview = None;
                    }
                }
                Action::SelectSkill(name) => {
                    self.selected_skill = Some(name);
                }
                Action::RefreshAll => {
                    self.spawn_core();
                    self.spawn_mcps();
                    self.spawn_runtimes();
                    self.set_status("Actualizando datos...", false);
                }
                Action::RefreshMcp => {
                    self.spawn_mcps();
                    self.set_status("Probando MCPs contra el runtime...", false);
                }
                Action::RefreshRuntimes => {
                    self.spawn_runtimes();
                    self.set_status("Detectando runtimes...", false);
                }
                Action::RefreshSessions => {
                    self.spawn_sessions();
                    self.set_status("Actualizando historial...", false);
                }
                Action::RefreshDoctor => {
                    self.spawn_doctor();
                    self.set_status("Ejecutando diagnóstico...", false);
                }
                Action::ReloadConfig => match config::load() {
                    Ok(cfg) => {
                        self.cfg = cfg;
                        self.config_path = config::config_path();
                        self.preview = None;
                        self.spawn_core();
                        self.spawn_mcps();
                        self.spawn_runtimes();
                        self.set_status("Configuración recargada.", false);
                    }
                    Err(error) => {
                        self.set_status(format!("Error de configuración: {error:#}"), true)
                    }
                },
                Action::Preview(request) => {
                    match context::resolve_context(
                        &self.cfg,
                        &request.workspace,
                        request.runtime,
                        request.task.clone(),
                        request.complexity,
                        request.profile,
                    ) {
                        Ok(manifest) => match serde_json::to_string_pretty(&manifest) {
                            Ok(json) => {
                                self.preview = Some(ContextPreview {
                                    workspace: manifest.workspace.name.clone(),
                                    runtime: manifest.runtime.clone(),
                                    complexity: manifest.complexity.to_string(),
                                    profile: manifest.profile.to_string(),
                                    json,
                                });
                                self.set_status(
                                    format!("Contexto resuelto para {}.", manifest.workspace.name),
                                    false,
                                );
                            }
                            Err(error) => self.set_status(
                                format!("No se pudo serializar el contexto: {error}"),
                                true,
                            ),
                        },
                        Err(error) => self
                            .set_status(format!("No se pudo resolver contexto: {error:#}"), true),
                    }
                }
                Action::Launch(request) => match crate::launch_workspace(
                    &self.cfg,
                    &request.workspace,
                    request.runtime,
                    request.task.clone(),
                    request.complexity,
                    request.profile,
                ) {
                    Ok(outcome) => {
                        self.set_status(
                            format!(
                                "{} lanzado en {} (pid {}). Contexto: {}",
                                request.runtime,
                                request.workspace,
                                outcome.pid,
                                outcome.manifest_path.display()
                            ),
                            false,
                        );
                        self.spawn_sessions();
                    }
                    Err(error) => {
                        self.set_status(format!("No se pudo lanzar el agente: {error:#}"), true)
                    }
                },
                Action::OpenShell(name) => {
                    let Some(ws) = self.workspaces.iter().find(|w| w.name == name) else {
                        self.set_status(format!("Workspace no encontrado: {name}"), true);
                        continue;
                    };
                    match runtime::open_shell(&ws.path) {
                        Ok(pid) => self.set_status(
                            format!("Terminal abierta en {} (pid {pid}).", ws.path.display()),
                            false,
                        ),
                        Err(error) => {
                            self.set_status(format!("No se pudo abrir terminal: {error:#}"), true)
                        }
                    }
                }
                Action::OpenFolder(path) => match open_folder(&path) {
                    Ok(()) => {
                        self.set_status(format!("Carpeta abierta: {}", path.display()), false)
                    }
                    Err(error) => {
                        self.set_status(format!("No se pudo abrir la carpeta: {error}"), true)
                    }
                },
                Action::OpenFile(path) => match open_file(&path) {
                    Ok(()) => {
                        self.set_status(format!("Archivo abierto: {}", path.display()), false)
                    }
                    Err(error) => {
                        self.set_status(format!("No se pudo abrir el archivo: {error}"), true)
                    }
                },
            }
        }
    }

    fn nav(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        ui.add_space(14.0);
        ui.label(
            RichText::new("Navegación")
                .small()
                .strong()
                .color(MUTED_COLOR),
        );
        for view in View::ALL {
            let selected = self.view == view;
            if ui.selectable_label(selected, view.label()).clicked() {
                actions.push(Action::SetView(view));
            }
            ui.add_space(2.0);
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
            ui.label(RichText::new("Rust + egui").small().color(MUTED_COLOR));
            ui.add_space(8.0);
        });
    }

    fn render_central(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        ui.horizontal(|ui| {
            ui.heading(self.view.label());
            if self.any_loading() {
                ui.spinner();
            }
        });
        ui.label(RichText::new(self.view.subtitle()).color(MUTED_COLOR));
        ui.add_space(6.0);
        ui.separator();
        match self.view {
            View::Workspaces => self.render_workspaces(ui, actions),
            View::Skills => self.render_skills(ui, actions),
            View::Mcps => self.render_mcps(ui, actions),
            View::Runtimes => self.render_runtimes(ui, actions),
            View::Sessions => self.render_sessions(ui, actions),
            View::Diagnostics => self.render_doctor(ui, actions),
            View::Settings => self.render_settings(ui, actions),
        }
    }

    fn render_workspaces(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        if let Some(error) = &self.core_error {
            ui.colored_label(ERR_COLOR, error);
            ui.add_space(4.0);
        }
        ui.horizontal(|ui| {
            ui.label("Buscar:");
            ui.text_edit_singleline(&mut self.search);
            if ui.button("Limpiar").clicked() {
                self.search.clear();
            }
        });
        if self.workspaces.is_empty() {
            if self.core_rx.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Cargando workspaces...");
                });
            } else {
                ui.label("Sin workspaces detectados.");
            }
            return;
        }
        let query = self.search.trim().to_lowercase();
        let filtered: Vec<&Workspace> = self
            .workspaces
            .iter()
            .filter(|workspace| {
                query.is_empty()
                    || workspace.name.to_lowercase().contains(&query)
                    || workspace
                        .alias
                        .as_deref()
                        .is_some_and(|alias| alias.to_lowercase().contains(&query))
                    || workspace.branch.to_lowercase().contains(&query)
            })
            .collect();
        ui.label(format!(
            "{} de {} workspaces",
            filtered.len(),
            self.workspaces.len()
        ));
        ui.add_space(4.0);
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                for ws in filtered {
                    let selected = self.selected_workspace.as_deref() == Some(ws.name.as_str());
                    let label = match &ws.alias {
                        Some(alias) => format!("{} ({})", ws.name, alias),
                        None => ws.name.clone(),
                    };
                    if ui
                        .selectable_label(selected, RichText::new(label).strong())
                        .clicked()
                    {
                        actions.push(Action::SelectWorkspace(ws.name.clone()));
                    }
                    let state = if ws.dirty { "dirty" } else { "clean" };
                    let mut detail =
                        format!("{} | {} | {} worktree(s)", ws.branch, state, ws.worktrees);
                    if !ws.stack.is_empty() {
                        detail.push_str(" | ");
                        detail.push_str(&ws.stack.join(", "));
                    }
                    ui.label(RichText::new(detail).small().color(if ws.dirty {
                        WARN_COLOR
                    } else {
                        MUTED_COLOR
                    }));
                    ui.add_space(6.0);
                }
            });
    }

    fn render_skills(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        ui.horizontal(|ui| {
            ui.label("Buscar:");
            ui.text_edit_singleline(&mut self.search);
            if ui.button("Limpiar").clicked() {
                self.search.clear();
            }
        });
        if self.skills.is_empty() {
            if self.core_rx.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Cargando skills...");
                });
            } else {
                ui.label("Sin skills válidas detectadas.");
            }
            return;
        }
        let query = self.search.trim().to_lowercase();
        let filtered: Vec<&Skill> = self
            .skills
            .iter()
            .filter(|skill| {
                query.is_empty()
                    || skill.name.to_lowercase().contains(&query)
                    || skill.dir_name.to_lowercase().contains(&query)
                    || skill
                        .description
                        .as_deref()
                        .is_some_and(|description| description.to_lowercase().contains(&query))
            })
            .collect();
        ui.label(format!(
            "{} de {} skills",
            filtered.len(),
            self.skills.len()
        ));
        ui.add_space(4.0);
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                for skill in filtered {
                    let selected = self.selected_skill.as_deref() == Some(skill.name.as_str());
                    let label = if skill.dir_name == skill.name {
                        skill.name.clone()
                    } else {
                        format!("{}  <-  {}", skill.name, skill.dir_name)
                    };
                    if ui.selectable_label(selected, label).clicked() {
                        actions.push(Action::SelectSkill(skill.name.clone()));
                    }
                    if let Some(description) = &skill.description {
                        let short: String = description.chars().take(120).collect();
                        ui.label(RichText::new(short).small().color(MUTED_COLOR));
                    }
                    ui.add_space(6.0);
                }
            });
    }

    fn render_mcps(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        ui.horizontal(|ui| {
            if ui.button("Probar MCPs").clicked() {
                actions.push(Action::RefreshMcp);
            }
            if self.mcp_rx.is_some() {
                ui.spinner();
                ui.label("Probando...");
            }
        });
        if let Some(error) = &self.mcp_error {
            ui.colored_label(ERR_COLOR, error);
            ui.add_space(4.0);
        }
        if self.mcps.is_empty() {
            if self.mcp_rx.is_some() {
                ui.label("Consultando configuración y estado de MCPs...");
            } else {
                ui.label("Sin MCPs detectados.");
            }
            return;
        }
        let query = self.search.trim().to_lowercase();
        let filtered: Vec<&McpInfo> = self
            .mcps
            .iter()
            .filter(|info| query.is_empty() || info.name.to_lowercase().contains(&query))
            .collect();
        ui.label(format!("{} de {} MCPs", filtered.len(), self.mcps.len()));
        ui.add_space(6.0);
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                for info in filtered {
                    egui::Frame::new()
                        .inner_margin(10.0)
                        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.strong(&info.name);
                                ui.colored_label(
                                    status_color(info.status),
                                    info.status.to_string().to_uppercase(),
                                );
                                ui.label(format!("policy: {}", info.policy));
                            });
                            ui.label(format!(
                                "configured: {} | enabled: {} | transport: {}",
                                yes_no(info.configured),
                                yes_no(info.effective_enabled),
                                info.transport
                            ));
                            ui.label(
                                RichText::new(format!("source: {}", info.source))
                                    .small()
                                    .color(MUTED_COLOR),
                            );
                            ui.monospace(&info.detail);
                        });
                    ui.add_space(8.0);
                }
            });
    }

    fn render_runtimes(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        ui.horizontal(|ui| {
            if ui.button("Detectar runtimes").clicked() {
                actions.push(Action::RefreshRuntimes);
            }
            if self.runtimes_rx.is_some() {
                ui.spinner();
            }
        });
        if self.runtimes.is_empty() {
            ui.label("Detectando runtimes...");
            return;
        }
        ui.add_space(6.0);
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                for info in &self.runtimes {
                    egui::Frame::new()
                        .inner_margin(10.0)
                        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.strong(runtime_label(info.runtime));
                                ui.colored_label(
                                    if info.available { OK_COLOR } else { ERR_COLOR },
                                    if info.available {
                                        "DISPONIBLE"
                                    } else {
                                        "NO DISPONIBLE"
                                    },
                                );
                                ui.label(format!("prioridad {}", info.priority));
                            });
                            ui.label(format!(
                                "versión: {}",
                                info.version.as_deref().unwrap_or("-")
                            ));
                            ui.monospace(
                                info.executable
                                    .as_deref()
                                    .map(|path| path.display().to_string())
                                    .unwrap_or_else(|| "-".into()),
                            );
                        });
                    ui.add_space(8.0);
                }
            });
    }

    fn render_sessions(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        ui.horizontal(|ui| {
            if ui.button("Actualizar historial").clicked() {
                actions.push(Action::RefreshSessions);
            }
            if self.sessions_rx.is_some() {
                ui.spinner();
            }
        });
        if let Some(error) = &self.sessions_error {
            ui.colored_label(ERR_COLOR, error);
            ui.add_space(4.0);
        }
        if self.sessions.is_empty() {
            ui.label("Sin sesiones registradas.");
            return;
        }
        ui.add_space(6.0);
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                for record in &self.sessions {
                    egui::Frame::new()
                        .inner_margin(10.0)
                        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.strong(&record.workspace);
                                ui.label(
                                    RichText::new(session::format_timestamp(record.timestamp_ms))
                                        .small()
                                        .color(MUTED_COLOR),
                                );
                            });
                            ui.label(format!(
                                "{} | {} | {} / {}",
                                record.runtime, record.profile, record.complexity, record.workspace
                            ));
                            if let Some(task) = &record.task {
                                if !task.is_empty() {
                                    ui.label(format!("tarea: {task}"));
                                }
                            }
                            if let Some(manifest) = &record.context_manifest {
                                ui.horizontal(|ui| {
                                    ui.monospace(manifest.display().to_string());
                                    if ui.button("Abrir manifiesto").clicked() {
                                        actions.push(Action::OpenFile(manifest.clone()));
                                    }
                                });
                            }
                        });
                    ui.add_space(8.0);
                }
            });
    }

    fn render_doctor(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        ui.horizontal(|ui| {
            if ui.button("Ejecutar diagnóstico").clicked() {
                actions.push(Action::RefreshDoctor);
            }
            if self.doctor_rx.is_some() {
                ui.spinner();
                ui.label("Ejecutando...");
            }
        });
        if let Some(error) = &self.doctor_error {
            ui.colored_label(ERR_COLOR, error);
            ui.add_space(4.0);
        }
        if let Some(output) = &self.doctor {
            ui.add_space(6.0);
            egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
                ui.monospace(output);
            });
        } else if self.doctor_rx.is_some() {
            ui.label("Recolectando diagnóstico...");
        } else {
            ui.label("Sin diagnóstico disponible.");
        }
    }

    fn render_settings(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("Abrir config.toml").clicked() {
                        actions.push(Action::OpenFile(self.config_path.clone()));
                    }
                    if ui.button("Recargar config").clicked() {
                        actions.push(Action::ReloadConfig);
                    }
                    if ui.button("Abrir carpeta de estado").clicked() {
                        actions.push(Action::OpenFolder(self.cfg.state_dir.clone()));
                    }
                });
                ui.add_space(10.0);
                egui::Grid::new("settings_paths")
                    .num_columns(2)
                    .striped(true)
                    .spacing([18.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("Config");
                        ui.monospace(self.config_path.display().to_string());
                        ui.end_row();
                        ui.label("Root");
                        ui.monospace(self.cfg.root.display().to_string());
                        ui.end_row();
                        ui.label("Skills dir");
                        ui.monospace(self.cfg.skills_dir.display().to_string());
                        ui.end_row();
                        ui.label("State dir");
                        ui.monospace(self.cfg.state_dir.display().to_string());
                        ui.end_row();
                        ui.label("OpenCode config");
                        ui.monospace(self.cfg.opencode_config_path().display().to_string());
                        ui.end_row();
                        ui.label("Codex config");
                        ui.monospace(self.cfg.codex_config_path().display().to_string());
                        ui.end_row();
                    });
                ui.add_space(12.0);
                ui.label(
                    RichText::new("WSX no modifica configuraciones globales de agentes.")
                        .color(MUTED_COLOR),
                );

                ui.add_space(14.0);
                ui.heading("Políticas MCP");
                if self.cfg.mcp_policies.is_empty() {
                    ui.label("Sin políticas explícitas.");
                } else {
                    for (name, policy) in &self.cfg.mcp_policies {
                        ui.label(format!("{name}: {policy}"));
                    }
                }

                ui.add_space(10.0);
                ui.heading("Aliases");
                if self.cfg.aliases.is_empty() {
                    ui.label("Sin aliases configurados.");
                } else {
                    for (alias, target) in &self.cfg.aliases {
                        ui.label(format!("{alias} -> {target}"));
                    }
                }

                ui.add_space(10.0);
                ui.heading("Asignaciones");
                if self.cfg.assignments.is_empty() {
                    ui.label("Sin asignaciones configuradas.");
                } else {
                    for assignment in &self.cfg.assignments {
                        let target = assignment
                            .workspace
                            .as_deref()
                            .unwrap_or("(infraestructura)");
                        ui.label(format!(
                            "{} -> {} | rol: {}{}",
                            assignment.skill,
                            target,
                            assignment.role,
                            if assignment.infrastructure {
                                " | requiere autorización"
                            } else {
                                ""
                            }
                        ));
                    }
                }

                ui.add_space(10.0);
                ui.heading("Skills pendientes de revisión");
                if self.cfg.pending_skill_review.is_empty() {
                    ui.label("Ninguna.");
                } else {
                    for skill in &self.cfg.pending_skill_review {
                        ui.label(skill);
                    }
                }
            });
    }

    fn workspace_detail(&mut self, ui: &mut egui::Ui, ws: &Workspace, actions: &mut Vec<Action>) {
        let form_before = (
            self.launch_runtime,
            self.launch_complexity,
            self.launch_profile,
            self.launch_task.clone(),
        );
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.heading(&ws.name);
                if let Some(alias) = &ws.alias {
                    ui.label(RichText::new(format!("alias: {alias}")).color(MUTED_COLOR));
                }
                ui.monospace(ws.path.display().to_string());
                ui.add_space(6.0);
                ui.label(format!(
                    "Rama: {} | {}",
                    ws.branch,
                    if ws.dirty { "dirty" } else { "clean" }
                ));
                if ws.dirty {
                    ui.colored_label(WARN_COLOR, "Hay cambios sin commitear en este workspace.");
                }
                if let Some(remote) = &ws.remote {
                    ui.label(format!("Remote: {remote}"));
                }
                ui.label(format!(
                    "Stack: {}",
                    if ws.stack.is_empty() {
                        "-".into()
                    } else {
                        ws.stack.join(", ")
                    }
                ));
                ui.label(format!("Worktrees: {}", ws.worktrees));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Abrir terminal").clicked() {
                        actions.push(Action::OpenShell(ws.name.clone()));
                    }
                    if ui.button("Abrir carpeta").clicked() {
                        actions.push(Action::OpenFolder(ws.path.clone()));
                    }
                });

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(8.0);
                ui.heading("Lanzar agente");
                ui.add_space(6.0);

                let runtime_text = runtime_label(self.launch_runtime);
                egui::ComboBox::from_label("Runtime")
                    .selected_text(runtime_text)
                    .show_ui(ui, |ui| {
                        for kind in [RuntimeKind::Opencode, RuntimeKind::Codex, RuntimeKind::Hermes]
                        {
                            ui.selectable_value(&mut self.launch_runtime, kind, runtime_label(kind));
                        }
                    });
                let complexity_text = self.launch_complexity.to_string();
                egui::ComboBox::from_label("Complejidad")
                    .selected_text(complexity_text)
                    .show_ui(ui, |ui| {
                        for complexity in
                            [Complexity::Fast, Complexity::Standard, Complexity::Deep]
                        {
                            ui.selectable_value(
                                &mut self.launch_complexity,
                                complexity,
                                complexity.to_string(),
                            );
                        }
                    });
                let profile_text = self.launch_profile.to_string();
                egui::ComboBox::from_label("Perfil")
                    .selected_text(profile_text)
                    .show_ui(ui, |ui| {
                        for profile in [
                            Profile::Development,
                            Profile::Review,
                            Profile::Debug,
                            Profile::Deploy,
                            Profile::Infrastructure,
                        ] {
                            ui.selectable_value(
                                &mut self.launch_profile,
                                profile,
                                profile.to_string(),
                            );
                        }
                    });
                ui.label("Tarea (opcional)");
                ui.text_edit_singleline(&mut self.launch_task);
                if matches!(
                    self.launch_profile,
                    Profile::Deploy | Profile::Infrastructure
                ) {
                    ui.add_space(4.0);
                    ui.colored_label(
                        WARN_COLOR,
                        "Perfil sensible: el manifiesto no autoriza operaciones remotas ni cambios productivos.",
                    );
                }
                ui.add_space(8.0);
                let task = {
                    let trimmed = self.launch_task.trim();
                    if trimmed.is_empty() {
                        None
                    } else {
                        Some(trimmed.to_owned())
                    }
                };
                let request = LaunchRequest {
                    workspace: ws.name.clone(),
                    runtime: self.launch_runtime,
                    complexity: self.launch_complexity,
                    profile: self.launch_profile,
                    task,
                };
                ui.horizontal(|ui| {
                    if ui.button("Previsualizar contexto").clicked() {
                        actions.push(Action::Preview(request.clone()));
                    }
                    if ui.button("Lanzar agente").clicked() {
                        actions.push(Action::Launch(request));
                    }
                });
                if let Some(preview) = &self.preview {
                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!(
                            "Contexto resuelto: {} | {} | {} / {}",
                            preview.workspace,
                            preview.runtime,
                            preview.profile,
                            preview.complexity
                        ))
                        .strong(),
                    );
                    egui::ScrollArea::both()
                        .max_height(260.0)
                        .auto_shrink(false)
                        .show(ui, |ui| {
                            ui.monospace(&preview.json);
                        });
                }
            });
        let form_after = (
            self.launch_runtime,
            self.launch_complexity,
            self.launch_profile,
            self.launch_task.clone(),
        );
        if form_before != form_after {
            self.preview = None;
        }
    }

    fn skill_detail(&self, ui: &mut egui::Ui, skill: &Skill, actions: &mut Vec<Action>) {
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.heading(&skill.name);
                ui.label(
                    RichText::new(format!("directorio: {}", skill.dir_name)).color(MUTED_COLOR),
                );
                let pending = self
                    .cfg
                    .pending_skill_review
                    .iter()
                    .any(|name| name == &skill.dir_name || name == &skill.name);
                if pending {
                    ui.colored_label(WARN_COLOR, "Pendiente de revisión.");
                }
                ui.add_space(8.0);
                if ui.button("Abrir SKILL.md").clicked() {
                    actions.push(Action::OpenFile(skill.file.clone()));
                }
                ui.add_space(8.0);
                ui.monospace(skill.file.display().to_string());
                ui.separator();
                match &skill.description {
                    Some(description) => {
                        ui.label(description);
                    }
                    None => {
                        ui.colored_label(MUTED_COLOR, "Sin descripción en frontmatter.");
                    }
                }
            });
    }
}

impl eframe::App for GuiApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll(&ctx);
        let mut actions = Vec::new();

        let selected_workspace = self
            .selected_workspace
            .as_ref()
            .and_then(|name| self.workspaces.iter().find(|w| &w.name == name))
            .cloned();
        let selected_skill = self
            .selected_skill
            .as_ref()
            .and_then(|name| self.skills.iter().find(|s| &s.name == name))
            .cloned();

        egui::Panel::top("wsx_header").show(ui, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.heading("WSX");
                ui.label(RichText::new("Agentic Workspace Manager").color(MUTED_COLOR));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Actualizar").clicked() {
                        actions.push(Action::RefreshAll);
                    }
                    if self.any_loading() {
                        ui.spinner();
                    }
                });
            });
            ui.add_space(4.0);
        });

        egui::Panel::bottom("wsx_status").show(ui, |ui| {
            ui.add_space(4.0);
            ui.colored_label(
                if self.status_error {
                    ERR_COLOR
                } else {
                    MUTED_COLOR
                },
                &self.status,
            );
            ui.add_space(4.0);
        });

        egui::Panel::left("wsx_nav")
            .resizable(false)
            .default_size(180.0)
            .show(ui, |ui| {
                self.nav(ui, &mut actions);
            });

        if self.view == View::Workspaces {
            if let Some(ws) = &selected_workspace {
                egui::Panel::right("wsx_detail")
                    .resizable(true)
                    .default_size(480.0)
                    .size_range(360.0..=760.0)
                    .show(ui, |ui| {
                        self.workspace_detail(ui, ws, &mut actions);
                    });
            }
        } else if self.view == View::Skills {
            if let Some(skill) = &selected_skill {
                egui::Panel::right("wsx_detail")
                    .resizable(true)
                    .default_size(420.0)
                    .size_range(300.0..=700.0)
                    .show(ui, |ui| {
                        self.skill_detail(ui, skill, &mut actions);
                    });
            }
        }

        egui::CentralPanel::default().show(ui, |ui| {
            self.render_central(ui, &mut actions);
        });

        self.handle_actions(actions);
    }
}

fn runtime_label(kind: RuntimeKind) -> &'static str {
    match kind {
        RuntimeKind::Opencode => "OpenCode",
        RuntimeKind::Codex => "Codex",
        RuntimeKind::Hermes => "Hermes",
    }
}

fn status_color(status: McpStatus) -> Color32 {
    match status {
        McpStatus::Connected => OK_COLOR,
        McpStatus::Error => ERR_COLOR,
        McpStatus::Unverified => WARN_COLOR,
        McpStatus::Disabled => MUTED_COLOR,
    }
}

fn yes_no(value: bool) -> &'static str {
    if value {
        "yes"
    } else {
        "no"
    }
}

fn open_folder(path: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        runtime::hidden_command("explorer.exe")
            .arg(runtime::windows_shell_path(path))
            .spawn()
            .map(|_| ())
    }
    #[cfg(not(windows))]
    {
        open_file(path)
    }
}

fn open_file(path: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        runtime::hidden_command("cmd")
            .args(["/C", "start", ""])
            .arg(runtime::windows_shell_path(path))
            .spawn()
            .map(|_| ())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(path)
            .spawn()
            .map(|_| ())
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map(|_| ())
    }
}
