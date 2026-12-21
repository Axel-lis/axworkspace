//! GUI nativa (egui + eframe): AXWorkspace sobre el núcleo determinístico de WSX.
//! La CLI sigue llamándose `wsx`; la aplicación gráfica se presenta como AXWorkspace.
mod board;
mod presentation;
mod icons;
mod theme;
mod views;
mod widgets;

use crate::config::{self, Assignment, Config, McpPolicy, MemoryProtocolConfig, SkillMode, UiDensity, UiPreferences};
use crate::context::{self, Complexity, ContextManifest, Profile};
use crate::mcp::{self, McpInfo, McpStatus};
use crate::registry::{self, DoctorReport, Skill, Workspace};
use crate::runtime::{self, RuntimeInfo, RuntimeKind};
use crate::session::{self, SessionRecord};
use crate::memory::MemoryDoctor;
use anyhow::{Context, Result};
use eframe::egui::{self, Color32, CornerRadius, Key, Margin, RichText, Stroke};
use icons::Icon;
use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::Duration;
use views::SkillFilter;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum View {
    Workspaces,
    Board,
    Skills,
    Mcps,
    Runtimes,
    Sessions,
    Diagnostics,
    Settings,
}

impl View {
    const ALL: [Self; 8] = [
        Self::Workspaces,
        Self::Board,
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
            Self::Board => "Board",
            Self::Skills => "Skills",
            Self::Mcps => "MCPs",
            Self::Runtimes => "Runtimes",
            Self::Sessions => "Sesiones",
            Self::Diagnostics => "Diagnóstico",
            Self::Settings => "Configuración",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Workspaces => Icon::Grid,
            Self::Board => Icon::List,
            Self::Skills => Icon::Sparkles,
            Self::Mcps => Icon::Plug,
            Self::Runtimes => Icon::Cpu,
            Self::Sessions => Icon::Clock,
            Self::Diagnostics => Icon::Activity,
            Self::Settings => Icon::Sliders,
        }
    }

    fn search_hint(self) -> String {
        format!("Buscar en {}…", self.label().to_lowercase())
    }
}

struct CoreData {
    workspaces: Vec<Workspace>,
    skills: Vec<Skill>,
    sessions: Vec<SessionRecord>,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct LaunchRequest {
    workspace: String,
    runtime: RuntimeKind,
    complexity: Complexity,
    profile: Profile,
    task: Option<String>,
    /// Directorio efectivo (worktree); `None` = checkout principal.
    worktree: Option<PathBuf>,
}

#[derive(Clone)]
pub(crate) struct SkillAssignmentRequest {
    skill_dir: String,
    skill_name: String,
    workspace: Option<String>,
    mode: SkillMode,
    role: String,
    infrastructure: bool,
}

struct ContextPreview {
    manifest: ContextManifest,
    json: String,
}

pub(crate) struct SkillDocCache {
    path: PathBuf,
    text: String,
    error: Option<String>,
}

pub(crate) struct SessionPreview {
    path: PathBuf,
    json: String,
}

#[derive(Clone)]
pub(crate) enum PendingConfirmation {
    Launch(LaunchRequest),
    SaveSettings,
    ReloadConfig,
    RemoveAssignment(usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PickerField {
    Root,
    SkillsDir,
    StateDir,
}

pub(crate) struct DirectoryPicker {
    field: PickerField,
    current: PathBuf,
    error: Option<String>,
}

#[derive(Clone)]
pub(crate) struct SettingsDraft {
    root: String,
    skills_dir: String,
    state_dir: String,
    aliases: Vec<(String, String)>,
    favorites: Vec<String>,
    mcp_policies: BTreeMap<String, McpPolicy>,
    assignments: Vec<Assignment>,
    default_runtime: RuntimeKind,
    density: UiDensity,
    confirm_sensitive_launch: bool,
    memory_protocol: MemoryProtocolConfig,
    new_alias_workspace: String,
    new_alias_value: String,
    new_assignment_skill: String,
    new_assignment_workspace: String,
    new_assignment_role: String,
    new_assignment_mode: SkillMode,
    new_assignment_infrastructure: bool,
    new_mcp_name: String,
    new_mcp_policy: McpPolicy,
    new_favorite: String,
}

impl SettingsDraft {
    fn from_config(cfg: &Config) -> Self {
        Self {
            root: cfg.root.to_string_lossy().into_owned(),
            skills_dir: cfg.skills_dir.to_string_lossy().into_owned(),
            state_dir: cfg.state_dir.to_string_lossy().into_owned(),
            aliases: cfg
                .aliases
                .iter()
                .map(|(workspace, alias)| (workspace.clone(), alias.clone()))
                .collect(),
            favorites: cfg.favorites.clone(),
            mcp_policies: cfg.mcp_policies.clone(),
            assignments: cfg.assignments.clone(),
            default_runtime: cfg.effective_runtime(),
            density: cfg.preferences.density,
            confirm_sensitive_launch: cfg.preferences.confirm_sensitive_launch,
            memory_protocol: cfg.engram.protocol.clone(),
            new_alias_workspace: String::new(),
            new_alias_value: String::new(),
            new_assignment_skill: String::new(),
            new_assignment_workspace: String::new(),
            new_assignment_role: String::new(),
            new_assignment_mode: SkillMode::Required,
            new_assignment_infrastructure: false,
            new_mcp_name: String::new(),
            new_mcp_policy: McpPolicy::OnDemand,
            new_favorite: String::new(),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum ConfigRefresh {
    None,
    Mcps,
    All,
}

#[derive(Clone)]
pub(crate) enum Action {
    SetView(View),
    SelectWorkspace(String),
    SelectSkill(String),
    RefreshAll,
    RefreshMcp,
    RefreshRuntimes,
    RefreshSessions,
    RefreshDoctor,
    RefreshMemoryDoctor,
    ReloadConfig,
    Preview(LaunchRequest),
    Launch(LaunchRequest),
    OpenShell(String),
    OpenFolder(PathBuf),
    OpenFile(PathBuf),
    OpenVsCode(PathBuf),
    OpenUrl(String),
    ToggleFavorite(String),
    SaveMcpPolicy { name: String, policy: McpPolicy },
    SetDefaultRuntime(RuntimeKind),
    AssignSkill(SkillAssignmentRequest),
    RemoveAssignment(usize),
    OpenManifest(PathBuf),
    ReuseSession(SessionRecord),
    CopyText(String),
    ConfirmPending,
    CancelPending,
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

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct WindowGeometry {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

fn window_geometry_path(state_dir: &Path) -> PathBuf {
    state_dir.join("ui.json")
}

fn load_window_geometry(state_dir: &Path) -> Option<WindowGeometry> {
    let text = std::fs::read_to_string(window_geometry_path(state_dir)).ok()?;
    let geometry: WindowGeometry = serde_json::from_str(&text).ok()?;
    if geometry.width >= 900.0 && geometry.height >= 560.0 && geometry.x.is_finite() && geometry.y.is_finite() {
        Some(geometry)
    } else {
        None
    }
}

fn save_window_geometry(state_dir: &Path, geometry: &WindowGeometry) {
    let Ok(text) = serde_json::to_string_pretty(geometry) else {
        return;
    };
    if std::fs::create_dir_all(state_dir).is_ok() {
        let _ = std::fs::write(window_geometry_path(state_dir), text);
    }
}

fn search_id() -> egui::Id {
    egui::Id::unique("ax_global_search")
}

pub(crate) struct GuiApp {
    board: board::Board,
    cfg: Config,
    config_path: PathBuf,
    config_snapshot: Option<Vec<u8>>,
    view: View,
    search: String,
    workspaces: Vec<Workspace>,
    skills: Vec<Skill>,
    mcps: Vec<McpInfo>,
    runtimes: Vec<RuntimeInfo>,
    sessions: Vec<SessionRecord>,
    doctor: Option<DoctorReport>,
    memory_doctor: Option<MemoryDoctor>,
    core_error: Option<String>,
    mcp_error: Option<String>,
    sessions_error: Option<String>,
    doctor_error: Option<String>,
    memory_doctor_error: Option<String>,
    selected_workspace: Option<String>,
    selected_skill: Option<String>,
    launch_runtime: RuntimeKind,
    launch_complexity: Complexity,
    launch_profile: Profile,
    launch_task: String,
    launch_worktree: Option<PathBuf>,
    worktree_lists: std::collections::BTreeMap<String, Vec<crate::registry::WorktreeInfo>>,
    preview: Option<ContextPreview>,
    status: String,
    status_error: bool,
    core_rx: Option<Receiver<std::result::Result<CoreData, String>>>,
    mcp_rx: Option<Receiver<std::result::Result<Vec<McpInfo>, String>>>,
    runtimes_rx: Option<Receiver<std::result::Result<Vec<RuntimeInfo>, String>>>,
    sessions_rx: Option<Receiver<std::result::Result<Vec<SessionRecord>, String>>>,
    doctor_rx: Option<Receiver<std::result::Result<DoctorReport, String>>>,
    memory_doctor_rx: Option<Receiver<std::result::Result<MemoryDoctor, String>>>,
    skill_filter: SkillFilter,
    skill_assign_workspace: String,
    skill_assign_mode: SkillMode,
    skill_assign_role: String,
    skill_assign_infrastructure: bool,
    skill_doc_cache: Option<SkillDocCache>,
    mcp_verified_at: Option<u64>,
    session_preview: Option<SessionPreview>,
    show_doctor_raw: bool,
    settings_draft: SettingsDraft,
    pending_confirmation: Option<PendingConfirmation>,
    picker: Option<DirectoryPicker>,
    window_geometry: Option<WindowGeometry>,
    last_geometry_save: f64,
    applied_density: UiDensity,
    focus_search: bool,
}

pub(crate) fn run(cfg: Config) -> Result<()> {
    let geometry = load_window_geometry(&cfg.state_dir);
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("AXWorkspace")
        .with_app_id("axworkspace")
        .with_inner_size([1360.0, 840.0])
        .with_min_inner_size([720.0, 560.0]);
    if let Some(geometry) = &geometry {
        viewport = viewport
            .with_position([geometry.x, geometry.y])
            .with_inner_size([geometry.width.max(720.0), geometry.height.max(560.0)]);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "AXWorkspace",
        options,
        Box::new(move |cc| {
            theme::apply_theme(&cc.egui_ctx, cfg.preferences.density);
            let mut app = GuiApp::new(cfg);
            app.window_geometry = geometry;
            Ok(Box::new(app))
        }),
    )
    .map_err(|error| anyhow::anyhow!("no se pudo iniciar la GUI: {error}"))
}

impl GuiApp {
    fn new(cfg: Config) -> Self {
        let draft = SettingsDraft::from_config(&cfg);
        let launch_runtime = cfg.effective_runtime();
        let applied_density = cfg.preferences.density;
        let mut app = Self {
            board: board::Board::default(),
            cfg,
            config_path: config::config_path(),
            config_snapshot: std::fs::read(config::config_path()).ok(),
            view: View::Workspaces,
            search: String::new(),
            workspaces: Vec::new(),
            skills: Vec::new(),
            mcps: Vec::new(),
            runtimes: Vec::new(),
            sessions: Vec::new(),
            doctor: None,
            memory_doctor: None,
            core_error: None,
            mcp_error: None,
            sessions_error: None,
            doctor_error: None,
            memory_doctor_error: None,
            selected_workspace: None,
            selected_skill: None,
            launch_runtime,
            launch_complexity: Complexity::Standard,
            launch_profile: Profile::Development,
            launch_task: String::new(),
            launch_worktree: None,
            worktree_lists: std::collections::BTreeMap::new(),
            preview: None,
            status: "Cargando workspaces, skills, MCPs, runtimes y diagnóstico…".into(),
            status_error: false,
            core_rx: None,
            mcp_rx: None,
            runtimes_rx: None,
            sessions_rx: None,
            doctor_rx: None,
            memory_doctor_rx: None,
            skill_filter: SkillFilter::All,
            skill_assign_workspace: String::new(),
            skill_assign_mode: SkillMode::Required,
            skill_assign_role: String::new(),
            skill_assign_infrastructure: false,
            skill_doc_cache: None,
            mcp_verified_at: None,
            session_preview: None,
            show_doctor_raw: false,
            settings_draft: draft,
            pending_confirmation: None,
            picker: None,
            window_geometry: None,
            last_geometry_save: 0.0,
            applied_density,
            focus_search: false,
        };
        #[cfg(debug_assertions)]
        if std::env::var_os("WSX_SYNTHETIC_BOARD_PREVIEW").is_some() {
            app.view = View::Board;
            app.board.enable_synthetic_preview();
        }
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
            || self.memory_doctor_rx.is_some()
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
                        registry::doctor_report(&cfg, workspace_count, skill_count)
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
                registry::doctor_report(&cfg, workspace_count, skill_count)
                    .map_err(|e| format!("{e:#}")),
            );
        });
    }

    fn spawn_memory_doctor(&mut self) {
        if self.memory_doctor_rx.is_some() { return; }
        let cfg = self.cfg.clone();
        let (tx, rx) = mpsc::channel();
        self.memory_doctor_rx = Some(rx);
        self.memory_doctor_error = None;
        thread::spawn(move || {
            let _ = tx.send(Ok(crate::memory::memory_doctor(&cfg, None)));
        });
    }

    fn poll(&mut self, ctx: &egui::Context) {
        match poll_slot(&mut self.core_rx) {
            PollState::Done(data) => {
                self.workspaces = data.workspaces;
                self.board.invalidate();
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
                    // La selección cambió por recarga: un worktree elegido antes ya no aplica.
                    self.launch_worktree = None;
                    self.worktree_lists.clear();
                    self.preview = None;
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
                        "Discovery actualizado: {} workspaces y {} skills.",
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
                self.mcp_verified_at = Some(session::now_ms());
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
            PollState::Done(report) => {
                self.doctor = Some(report);
                self.doctor_error = None;
            }
            PollState::Failed(error) => {
                self.doctor_error = Some(error);
                self.set_status("Error en diagnóstico.", true);
            }
            PollState::Pending => {}
        }

        match poll_slot(&mut self.memory_doctor_rx) {
            PollState::Done(report) => { self.memory_doctor = Some(report); self.memory_doctor_error = None; }
            PollState::Failed(error) => { self.memory_doctor_error = Some(error); }
            PollState::Pending => {}
        }

        if self.view == View::Board || self.board.is_running() {
            self.board.poll(ctx, &self.cfg, &self.workspaces, self.core_rx.is_none());
        }
        if self.any_loading() {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
    }

    fn persist_config(
        &mut self,
        new_cfg: Config,
        success: String,
        refresh: ConfigRefresh,
    ) -> bool {
        match config::save_to(&self.config_path, &new_cfg) {
            Ok(()) => {
                self.cfg = new_cfg;
                self.config_snapshot = std::fs::read(&self.config_path).ok();
                self.settings_draft = SettingsDraft::from_config(&self.cfg);
                self.launch_runtime = self.cfg.effective_runtime();
                match refresh {
                    ConfigRefresh::None => {}
                    ConfigRefresh::Mcps => self.spawn_mcps(),
                    ConfigRefresh::All => {
                        self.spawn_core();
                        self.spawn_mcps();
                        self.spawn_runtimes();
                    }
                }
                self.set_status(success, false);
                true
            }
            Err(error) => {
                self.set_status(
                    format!("No se pudo guardar la configuración de AXWorkspace: {error:#}"),
                    true,
                );
                false
            }
        }
    }

    fn reload_config_now(&mut self) {
        match config::load() {
            Ok(cfg) => {
                self.cfg = cfg;
                self.config_path = config::config_path();
                self.config_snapshot = std::fs::read(&self.config_path).ok();
                self.settings_draft = SettingsDraft::from_config(&self.cfg);
                self.launch_runtime = self.cfg.effective_runtime();
                self.launch_worktree = None;
                self.worktree_lists.clear();
                self.preview = None;
                self.spawn_core();
                self.spawn_mcps();
                self.spawn_runtimes();
                self.set_status("Configuración recargada.", false);
            }
            Err(error) => {
                self.set_status(format!("Error de configuración: {error:#}"), true)
            }
        }
    }

    fn do_launch(&mut self, request: LaunchRequest) {
        match crate::launch_workspace(
            &self.cfg,
            &request.workspace,
            request.runtime,
            request.task.clone(),
            request.complexity,
            request.profile,
            request.worktree.as_deref(),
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
        }
    }

    fn handle_actions(&mut self, actions: Vec<Action>) {
        for action in actions {
            match action {
                Action::SetView(view) => {
                    self.view = view;
                    self.search.clear();
                    if view == View::Board { self.board.invalidate(); }
                    if view == View::Diagnostics { self.spawn_memory_doctor(); }
                    if view == View::Settings {
                        self.sync_settings_draft_if_clean();
                    }
                }
                Action::SelectWorkspace(name) => {
                    if self.selected_workspace.as_deref() != Some(name.as_str()) {
                        self.selected_workspace = Some(name);
                        self.launch_task.clear();
                        self.launch_worktree = None;
                        self.preview = None;
                    }
                }
                Action::SelectSkill(name) => {
                    if self.selected_skill.as_deref() != Some(name.as_str()) {
                        self.selected_skill = Some(name);
                        self.skill_assign_workspace = self
                            .workspaces
                            .first()
                            .map(|workspace| workspace.name.clone())
                            .unwrap_or_else(|| "__general__".to_owned());
                        self.skill_assign_mode = SkillMode::Required;
                        self.skill_assign_role.clear();
                        self.skill_assign_infrastructure = false;
                    }
                }
                Action::RefreshAll => {
                    self.worktree_lists.clear();
                    self.spawn_core();
                    self.spawn_mcps();
                    self.spawn_runtimes();
                    self.set_status("Actualizando datos…", false);
                }
                Action::RefreshMcp => {
                    self.spawn_mcps();
                    self.set_status("Probando MCPs contra el runtime…", false);
                }
                Action::RefreshRuntimes => {
                    self.spawn_runtimes();
                    self.set_status("Detectando runtimes…", false);
                }
                Action::RefreshSessions => {
                    self.spawn_sessions();
                    self.set_status("Actualizando historial…", false);
                }
                Action::RefreshDoctor => {
                    self.spawn_doctor();
                    self.spawn_memory_doctor();
                    self.set_status("Ejecutando diagnóstico…", false);
                }
                Action::RefreshMemoryDoctor => {
                    self.memory_doctor = None;
                    self.spawn_memory_doctor();
                    self.set_status("Actualizando memoria de proyectos…", false);
                }
                Action::ReloadConfig => {
                    if self.settings_is_dirty() {
                        self.pending_confirmation = Some(PendingConfirmation::ReloadConfig);
                    } else {
                        self.reload_config_now();
                    }
                }
                Action::Preview(request) => {
                    match context::resolve_context_in(
                        &self.cfg,
                        &request.workspace,
                        request.runtime,
                        request.task.clone(),
                        request.complexity,
                        request.profile,
                        request.worktree.as_deref(),
                    ) {
                        Ok(manifest) => match serde_json::to_string_pretty(&manifest) {
                            Ok(json) => {
                                let workspace = manifest.workspace.name.clone();
                                self.preview = Some(ContextPreview { manifest, json });
                                self.set_status(
                                    format!("Contexto resuelto para {workspace}."),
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
                Action::Launch(request) => {
                    let sensitive = matches!(
                        request.profile,
                        Profile::Deploy | Profile::Infrastructure
                    );
                    if sensitive && self.cfg.preferences.confirm_sensitive_launch {
                        self.pending_confirmation = Some(PendingConfirmation::Launch(request));
                        self.set_status(
                            "Perfil sensible: confirmá el lanzamiento para continuar.",
                            false,
                        );
                    } else {
                        self.do_launch(request);
                    }
                }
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
                Action::OpenVsCode(path) => match runtime::open_visual_studio_code(&path) {
                    Ok(()) => self
                        .set_status(format!("VS Code abierto en {}", path.display()), false),
                    Err(error) => self
                        .set_status(format!("No se pudo abrir VS Code: {error:#}"), true),
                },
                Action::OpenUrl(url) => match runtime::open_url(&url) {
                    Ok(()) => self.set_status(format!("Abriendo {url} en el navegador."), false),
                    Err(error) => {
                        self.set_status(format!("No se pudo abrir la URL: {error:#}"), true)
                    }
                },
                Action::ToggleFavorite(name) => {
                    let mut new_cfg = self.cfg.clone();
                    if let Some(pos) = new_cfg
                        .favorites
                        .iter()
                        .position(|favorite| favorite.eq_ignore_ascii_case(&name))
                    {
                        new_cfg.favorites.remove(pos);
                        self.persist_config(
                            new_cfg,
                            format!("{name} quitado de favoritos."),
                            ConfigRefresh::None,
                        );
                    } else {
                        new_cfg.favorites.push(name.clone());
                        self.persist_config(
                            new_cfg,
                            format!("{name} agregado a favoritos."),
                            ConfigRefresh::None,
                        );
                    }
                }
                Action::SaveMcpPolicy { name, policy } => {
                    let mut new_cfg = self.cfg.clone();
                    new_cfg.mcp_policies.insert(name.clone(), policy);
                    let label = views::mcp_policy_label(policy);
                    self.persist_config(
                        new_cfg,
                        format!("Política de {name} guardada como «{label}». Verificando MCPs…"),
                        ConfigRefresh::Mcps,
                    );
                }
                Action::SetDefaultRuntime(kind) => {
                    let mut new_cfg = self.cfg.clone();
                    new_cfg.default_runtime = if kind == RuntimeKind::Opencode {
                        None
                    } else {
                        Some(kind)
                    };
                    self.launch_runtime = kind;
                    self.persist_config(
                        new_cfg,
                        format!("Runtime predeterminado: {}.", runtime_label(kind)),
                        ConfigRefresh::None,
                    );
                }
                Action::AssignSkill(request) => {
                    let mut new_cfg = self.cfg.clone();
                    let existing = new_cfg.assignments.iter_mut().find(|assignment| {
                        (assignment.skill.eq_ignore_ascii_case(&request.skill_dir)
                            || assignment.skill.eq_ignore_ascii_case(&request.skill_name))
                            && match (&assignment.workspace, &request.workspace) {
                                (Some(left), Some(right)) => left.eq_ignore_ascii_case(right),
                                (None, None) => true,
                                _ => false,
                            }
                    });
                    let target = request.workspace.clone().unwrap_or_else(|| "General".to_owned());
                    if let Some(assignment) = existing {
                        assignment.mode = request.mode;
                        assignment.role = request.role.clone();
                        assignment.infrastructure = request.infrastructure;
                        self.persist_config(
                            new_cfg,
                            format!(
                                "Asociación de {} en {target} actualizada.",
                                request.skill_name
                            ),
                            ConfigRefresh::None,
                        );
                    } else {
                        new_cfg.assignments.push(Assignment {
                            skill: request.skill_dir.clone(),
                            workspace: request.workspace.clone(),
                            role: request.role.clone(),
                            infrastructure: request.infrastructure,
                            note: String::new(),
                            mode: request.mode,
                        });
                        self.persist_config(
                            new_cfg,
                            format!(
                                "{} asociado a {target} como {}.",
                                request.skill_name, request.mode
                            ),
                            ConfigRefresh::None,
                        );
                    }
                }
                Action::RemoveAssignment(index) => {
                    self.pending_confirmation = Some(PendingConfirmation::RemoveAssignment(index));
                }
                Action::OpenManifest(path) => match std::fs::read_to_string(&path) {
                    Ok(json) => {
                        self.session_preview = Some(SessionPreview {
                            path: path.clone(),
                            json,
                        });
                        self.set_status(
                            format!("Manifest abierto: {}", path.display()),
                            false,
                        );
                    }
                    Err(error) => self.set_status(
                        format!("No se pudo leer el manifiesto {}: {error}", path.display()),
                        true,
                    ),
                },
                Action::ReuseSession(record) => self.prepare_session_from_record(record),
                Action::CopyText(text) => match copy_to_clipboard(&text) {
                    Ok(()) => self.set_status("Salida copiada al portapapeles.", false),
                    Err(error) => {
                        self.set_status(format!("No se pudo copiar al portapapeles: {error:#}"), true)
                    }
                },
                Action::ConfirmPending => {
                    if let Some(pending) = self.pending_confirmation.take() {
                        match pending {
                            PendingConfirmation::Launch(request) => self.do_launch(request),
                            PendingConfirmation::SaveSettings => self.save_settings_now(),
                            PendingConfirmation::ReloadConfig => self.reload_config_now(),
                            PendingConfirmation::RemoveAssignment(index) => {
                                self.remove_assignment_now(index)
                            }
                        }
                    }
                }
                Action::CancelPending => {
                    self.pending_confirmation = None;
                    self.set_status("Operación cancelada.", false);
                }
            }
        }
    }

    fn filtered_workspace_names(&self) -> Vec<String> {
        let query = self.search.trim().to_lowercase();
        self.workspaces
            .iter()
            .filter(|workspace| {
                query.is_empty()
                    || workspace.name.to_lowercase().contains(&query)
                    || workspace
                        .alias
                        .as_deref()
                        .is_some_and(|alias| alias.to_lowercase().contains(&query))
                    || workspace.branch.to_lowercase().contains(&query)
                    || workspace.stack.join(" ").to_lowercase().contains(&query)
            })
            .map(|workspace| workspace.name.clone())
            .collect()
    }

    fn filtered_skill_names(&self) -> Vec<String> {
        let query = self.search.trim().to_lowercase();
        self.skills
            .iter()
            .filter(|skill| {
                if !views::skill_matches_filter(
                    self.skill_filter,
                    &views::skill_categories(&self.cfg, skill),
                ) {
                    return false;
                }
                if query.is_empty() {
                    return true;
                }
                let mut values = vec![
                    skill.name.as_str(),
                    skill.dir_name.as_str(),
                    skill.description.as_deref().unwrap_or(""),
                ];
                for assignment in views::skill_assignments(&self.cfg, skill) {
                    values.push(assignment.workspace.as_deref().unwrap_or(""));
                    values.push(assignment.role.as_str());
                }
                views::query_matches(&query, &values.to_vec())
            })
            .map(|skill| skill.name.clone())
            .collect()
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let input = ctx.input(|i| {
            (
                i.modifiers.command,
                i.key_pressed(Key::F5),
                i.key_pressed(Key::F),
                i.key_pressed(Key::R),
                i.key_pressed(Key::ArrowDown),
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::Escape),
            )
        });
        let (command, f5, f_key, r_key, down, up, escape) = input;
        if f5 {
            actions.push(Action::RefreshAll);
        }
        if command && f_key {
            self.focus_search = true;
        }
        if command && r_key {
            actions.push(Action::RefreshAll);
        }
        if command {
            let number_keys = [
                Key::Num1,
                Key::Num2,
                Key::Num3,
                Key::Num4,
                Key::Num5,
                Key::Num6,
                Key::Num7,
                Key::Num8,
            ];
            let pressed = ctx.input(|i| {
                number_keys
                    .iter()
                    .enumerate()
                    .filter_map(|(index, key)| i.key_pressed(*key).then_some(index))
                    .collect::<Vec<_>>()
            });
            for index in pressed {
                if let Some(view) = View::ALL.get(index) {
                    actions.push(Action::SetView(*view));
                }
            }
        }
        if escape {
            if self.pending_confirmation.is_some() {
                actions.push(Action::CancelPending);
            } else if self.picker.is_some() {
                self.picker = None;
            } else if self.session_preview.is_some() {
                self.session_preview = None;
            } else if self.preview.is_some() {
                self.preview = None;
            }
            return;
        }
        if !down && !up {
            return;
        }
        let focused = ctx.memory(|memory| memory.focused());
        let search_focused = focused == Some(search_id());
        if !search_focused && focused.is_some() {
            return;
        }
        match self.view {
            View::Workspaces => {
                let names = self.filtered_workspace_names();
                if names.is_empty() {
                    return;
                }
                let current = self
                    .selected_workspace
                    .as_ref()
                    .and_then(|name| names.iter().position(|candidate| candidate == name))
                    .unwrap_or(0);
                let next = if down {
                    (current + 1).min(names.len() - 1)
                } else {
                    current.saturating_sub(1)
                };
                if let Some(name) = names.get(next) {
                    actions.push(Action::SelectWorkspace(name.clone()));
                }
            }
            View::Skills => {
                let names = self.filtered_skill_names();
                if names.is_empty() {
                    return;
                }
                let current = self
                    .selected_skill
                    .as_ref()
                    .and_then(|name| names.iter().position(|candidate| candidate == name))
                    .unwrap_or(0);
                let next = if down {
                    (current + 1).min(names.len() - 1)
                } else {
                    current.saturating_sub(1)
                };
                if let Some(name) = names.get(next) {
                    actions.push(Action::SelectSkill(name.clone()));
                }
            }
            _ => {}
        }
    }

    fn maybe_save_geometry(&mut self, ctx: &egui::Context) {
        let (outer, inner, now) = ctx.input(|i| {
            let viewport = i.viewport();
            (
                viewport.outer_rect,
                viewport.inner_rect,
                i.time,
            )
        });
        let (Some(outer), Some(inner)) = (outer, inner) else {
            return;
        };
        let geometry = WindowGeometry {
            x: outer.min.x,
            y: outer.min.y,
            width: inner.width(),
            height: inner.height(),
        };
        let changed = self.window_geometry.as_ref().is_none_or(|old| {
            (old.x - geometry.x).abs() > 1.0
                || (old.y - geometry.y).abs() > 1.0
                || (old.width - geometry.width).abs() > 1.0
                || (old.height - geometry.height).abs() > 1.0
        });
        if changed && now - self.last_geometry_save > 1.0 {
            save_window_geometry(&self.cfg.state_dir, &geometry);
            self.window_geometry = Some(geometry);
            self.last_geometry_save = now;
        }
    }

    fn nav_badge(&self, view: View) -> Option<String> {
        match view {
            View::Workspaces if !self.workspaces.is_empty() => Some(self.workspaces.len().to_string()),
            View::Skills if !self.skills.is_empty() => Some(self.skills.len().to_string()),
            View::Mcps if !self.mcps.is_empty() => {
                let connected = self
                    .mcps
                    .iter()
                    .filter(|info| info.status == McpStatus::Connected)
                    .count();
                Some(format!("{connected}/{}", self.mcps.len()))
            }
            View::Runtimes if !self.runtimes.is_empty() => {
                let available = self.runtimes.iter().filter(|info| info.available).count();
                Some(format!("{available}/{}", self.runtimes.len()))
            }
            View::Sessions if !self.sessions.is_empty() => Some(self.sessions.len().to_string()),
            _ => None,
        }
    }

    fn nav(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        ui.add_space(6.0);
        ui.label(
            RichText::new("NAVEGACIÓN")
                .small()
                .strong()
                .color(theme::TEXT_FAINT),
        );
        ui.add_space(8.0);
        for view in View::ALL {
            let selected = self.view == view;
            let width = ui.available_width().max(120.0);
            let (rect, response) =
                ui.allocate_exact_size(egui::vec2(width, 38.0), egui::Sense::click());
            if response.clicked() && !selected {
                actions.push(Action::SetView(view));
            }
            let painter = ui.painter();
            if selected {
                painter.rect_filled(rect, CornerRadius::same(9), theme::accent_dim());
                painter.rect_stroke(
                    rect,
                    CornerRadius::same(9),
                    Stroke::new(1.0, theme::tint(theme::ACCENT, 130)),
                    egui::StrokeKind::Inside,
                );
                painter.rect_filled(
                    egui::Rect::from_min_size(rect.min, egui::vec2(3.0, rect.height())),
                    CornerRadius::same(2),
                    theme::ACCENT,
                );
            } else if response.hovered() {
                painter.rect_filled(rect, CornerRadius::same(9), theme::SURFACE);
            }
            let icon_rect = egui::Rect::from_min_size(
                egui::pos2(rect.min.x + 12.0, rect.center().y - 9.0),
                egui::vec2(18.0, 18.0),
            );
            icons::paint(
                painter,
                icon_rect,
                view.icon(),
                if selected {
                    theme::ACCENT_LIGHT
                } else {
                    theme::TEXT_MUTED
                },
            );
            painter.text(
                egui::pos2(rect.min.x + 40.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                view.label(),
                egui::FontId::proportional(13.5),
                if selected { theme::TEXT } else { theme::TEXT_MUTED },
            );
            if let Some(badge) = self.nav_badge(view) {
                let font = egui::FontId::proportional(11.0);
                let text_width = painter
                    .layout_no_wrap(badge.clone(), font.clone(), Color32::WHITE)
                    .size()
                    .x;
                let badge_rect = egui::Rect::from_min_size(
                    egui::pos2(rect.max.x - text_width - 20.0, rect.center().y - 10.0),
                    egui::vec2(text_width + 12.0, 20.0),
                );
                painter.rect_filled(badge_rect, CornerRadius::same(255), theme::SURFACE_RAISED);
                painter.text(
                    badge_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    badge,
                    font,
                    theme::TEXT_MUTED,
                );
            }
            ui.add_space(3.0);
        }

        if ui.available_height() > 130.0 {
        ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
            widgets::show_card(ui, theme::SURFACE, false, |ui| {
                // bottom_up invierte el orden visual: se agregan al revés.
                ui.label(
                    RichText::new("Los comandos list, status, doctor, context y launch siguen disponibles.")
                        .small()
                        .color(theme::TEXT_MUTED),
                );
                ui.monospace(RichText::new("wsx").color(theme::TEXT));
                ui.label(
                    RichText::new("CLI")
                        .small()
                        .strong()
                        .color(theme::TEXT_FAINT),
                );
            });
        });
        }
    }

    fn render_pending_confirmation(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let Some(pending) = self.pending_confirmation.clone() else {
            return;
        };
        let (title, body, confirm_label) = match &pending {
            PendingConfirmation::Launch(request) => (
                "Confirmar lanzamiento sensible",
                format!(
                    "Vas a lanzar {} en {} con perfil {}. El manifiesto no autoriza deploys, cambios productivos ni operaciones remotas; esas acciones siguen necesitando autorización explícita en cada caso.",
                    runtime_label(request.runtime),
                    request.workspace,
                    request.profile
                ),
                "Lanzar sesión",
            ),
            PendingConfirmation::SaveSettings => (
                "Confirmar guardado de configuración",
                "Se guardará la configuración personal de AXWorkspace. No se modifican configuraciones globales de agentes ni archivos SKILL.md originales.".to_owned(),
                "Guardar configuración",
            ),
            PendingConfirmation::ReloadConfig => (
                "Descartar cambios sin guardar",
                "Tenés cambios en el formulario de Configuración. Si recargás ahora, esos cambios se descartan y se vuelve a leer config.toml.".to_owned(),
                "Recargar y descartar",
            ),
            PendingConfirmation::RemoveAssignment(index) => {
                let detail = self
                    .cfg
                    .assignments
                    .get(*index)
                    .map(|assignment| {
                        format!(
                            "Se quitará la asociación {} → {}.",
                            assignment.skill,
                            assignment.workspace.as_deref().unwrap_or("General")
                        )
                    })
                    .unwrap_or_else(|| "Se quitará la asociación seleccionada.".to_owned());
                ("Quitar asociación de skill", detail, "Quitar asociación")
            }
        };
        let confirm_kind = if matches!(pending, PendingConfirmation::RemoveAssignment(_)) {
            widgets::ButtonKind::Danger
        } else {
            widgets::ButtonKind::Primary
        };
        let mut open = true;
        egui::Window::new(title)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .default_width(460.0)
            .show(ctx, |ui| {
                ui.label(RichText::new(body).color(theme::TEXT_MUTED));
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if widgets::action_button(
                        ui,
                        Some(Icon::Check),
                        confirm_label,
                        confirm_kind,
                        true,
                        0.0,
                        "",
                    )
                    .clicked()
                    {
                        actions.push(Action::ConfirmPending);
                    }
                    if widgets::action_button(
                        ui,
                        Some(Icon::Close),
                        "Cancelar",
                        widgets::ButtonKind::Ghost,
                        true,
                        0.0,
                        "Esc",
                    )
                    .clicked()
                    {
                        actions.push(Action::CancelPending);
                    }
                });
            });
        if !open {
            actions.push(Action::CancelPending);
        }
    }

    fn handle_board_event(&mut self, event: board::Event, actions: &mut Vec<Action>) {
        match event {
            board::Event::Open(name) => { actions.push(Action::SelectWorkspace(name)); actions.push(Action::SetView(View::Workspaces)); },
            board::Event::Favorite(name) => {
                if self.settings_is_dirty() || std::fs::read(&self.config_path).ok() != self.config_snapshot || config::load_from(&self.config_path).ok().as_ref() != Some(&self.cfg) {
                    self.set_status("La configuracion cambio; recargala o guarda el borrador antes de fijar.", true);
                } else { actions.push(Action::ToggleFavorite(name)); }
            },
            board::Event::SaveMappings(mappings) => {
                let mut next = self.cfg.clone(); next.engram.projects = mappings;
                self.save_board_config(next);
            },
            board::Event::SaveColor(name, color) => {
                let mut next = self.cfg.clone(); next.engram.board_colors.insert(name, color);
                self.save_board_config(next);
            }
        }
    }
    fn save_board_config(&mut self, next: Config) {
        // Never silently overwrite externally modified config or an unsaved settings draft.
        if self.settings_is_dirty() { self.set_status("Hay cambios pendientes en Configuracion; guardalos o descartalos antes de vincular.", true); return; }
        if std::fs::read(&self.config_path).ok() != self.config_snapshot { self.set_status("La configuracion cambio externamente; recargala antes de guardar.", true); return; }
        match config::load_from(&self.config_path) {
            Ok(current) if current == self.cfg => {
                if self.persist_config(next, "Preferencias del Board guardadas.".into(), ConfigRefresh::None) { self.board.invalidate(); }
            }
            _ => self.set_status("La configuracion cambio externamente; recargala antes de guardar.", true),
        }
    }

    fn render_central(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        egui::Frame::new()
            .fill(theme::BG)
            .inner_margin(Margin::symmetric(18, 14))
            .show(ui, |ui| match self.view {
                View::Workspaces => self.render_workspaces(ui, actions),
                View::Board => {
                    let event = self.board.render(ui, &self.cfg, &self.workspaces, &self.search);
                    if let Some(event) = event { self.handle_board_event(event, actions); }
                },
                View::Skills => self.render_skills(ui, actions),
                View::Mcps => self.render_mcps(ui, actions),
                View::Runtimes => self.render_runtimes(ui, actions),
                View::Sessions => self.render_sessions(ui, actions),
                View::Diagnostics => self.render_doctor(ui, actions),
                View::Settings => self.render_settings(ui, actions),
            });
    }
}

impl eframe::App for GuiApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll(&ctx);
        if self.applied_density != self.cfg.preferences.density {
            theme::apply_density(&ctx, self.cfg.preferences.density);
            self.applied_density = self.cfg.preferences.density;
        }
        let mut actions = Vec::new();
        self.handle_shortcuts(&ctx, &mut actions);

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

        egui::Panel::top("ax_header")
            .frame(
                egui::Frame::new()
                    .fill(theme::SURFACE_DEEP)
                    .inner_margin(Margin::symmetric(16, 10)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (logo, _) = ui.allocate_exact_size(egui::vec2(38.0, 38.0), egui::Sense::hover());
                    let painter = ui.painter();
                    painter.rect_filled(logo, CornerRadius::same(10), theme::ACCENT);
                    painter.text(
                        logo.center(),
                        egui::Align2::CENTER_CENTER,
                        "AX",
                        egui::FontId::proportional(14.0),
                        Color32::WHITE,
                    );
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("AXWorkspace")
                                .strong()
                                .size(16.0)
                                .color(theme::TEXT),
                        );
                        ui.label(
                            RichText::new("Agentic Workspace Manager · CLI wsx")
                                .small()
                                .color(theme::TEXT_MUTED),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::icon_button(
                            ui,
                            Icon::Refresh,
                            "Actualizar todo (Ctrl+R / F5)",
                            false,
                            true,
                        )
                        .clicked()
                        {
                            actions.push(Action::RefreshAll);
                        }
                        if self.any_loading() {
                            ui.spinner();
                        }
                        let hint = self.view.search_hint();
                        let search_response = ui.add(
                            egui::TextEdit::singleline(&mut self.search)
                                .id(search_id())
                                .hint_text(hint)
                                .desired_width(300.0),
                        );
                        if self.focus_search {
                            search_response.request_focus();
                            self.focus_search = false;
                        }
                    });
                });
            });

        egui::Panel::bottom("ax_status")
            .frame(
                egui::Frame::new()
                    .fill(theme::SURFACE_DEEP)
                    .inner_margin(Margin::symmetric(14, 7)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    widgets::status_dot(
                        ui,
                        if self.status_error {
                            theme::ERROR
                        } else if self.any_loading() {
                            theme::WARN
                        } else {
                            theme::SUCCESS
                        },
                        "",
                    );
                    ui.label(RichText::new(&self.status).color(if self.status_error {
                        theme::ERROR
                    } else {
                        theme::TEXT_MUTED
                    }));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.settings_is_dirty() {
                            ui.colored_label(
                                theme::WARN,
                                "Cambios sin guardar en Configuración",
                            );
                        } else {
                            ui.label(
                                RichText::new(format!(
                                    "{} workspaces · {} skills · {} MCPs",
                                    self.workspaces.len(),
                                    self.skills.len(),
                                    self.mcps.len()
                                ))
                                .small()
                                .color(theme::TEXT_FAINT),
                            );
                        }
                    });
                });
            });

        egui::Panel::left("ax_nav")
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(18, 20, 26))
                    .inner_margin(Margin::symmetric(12, 10)),
            )
            .resizable(false)
            .default_size(236.0)
            .show(ui, |ui| {
                self.nav(ui, &mut actions);
            });

        if self.view == View::Workspaces {
            if let Some(ws) = &selected_workspace {
                egui::Panel::right("ax_detail")
                    .frame(
                        egui::Frame::new()
                            .fill(theme::SURFACE_DEEP)
                            .inner_margin(Margin::symmetric(14, 12)),
                    )
                    .resizable(true)
                    .default_size(500.0)
                    .size_range(380.0..=780.0)
                    .show(ui, |ui| {
                        self.workspace_detail(ui, ws, &mut actions);
                    });
            }
        } else if self.view == View::Skills {
            if let Some(skill) = &selected_skill {
                egui::Panel::right("ax_detail")
                    .frame(
                        egui::Frame::new()
                            .fill(theme::SURFACE_DEEP)
                            .inner_margin(Margin::symmetric(14, 12)),
                    )
                    .resizable(true)
                    .default_size(500.0)
                    .size_range(360.0..=760.0)
                    .show(ui, |ui| {
                        self.skill_detail(ui, skill, &mut actions);
                    });
            }
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG).inner_margin(Margin::ZERO))
            .show(ui, |ui| {
                self.render_central(ui, &mut actions);
            });

        self.render_picker(&ctx, &mut actions);
        self.render_pending_confirmation(&ctx, &mut actions);
        self.handle_actions(actions);
        self.maybe_save_geometry(&ctx);
    }
}

pub(crate) fn runtime_label(kind: RuntimeKind) -> &'static str {
    match kind {
        RuntimeKind::Opencode => "OpenCode",
        RuntimeKind::Codex => "Codex",
        RuntimeKind::Hermes => "Hermes",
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

fn copy_to_clipboard(text: &str) -> Result<()> {
    #[cfg(windows)]
    {
        let mut child = runtime::hidden_command("clip.exe")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .context("no se encontró clip.exe para copiar al portapapeles")?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(text.as_bytes())
                .context("no se pudo escribir en el portapapeles")?;
        }
        let status = child
            .wait()
            .context("falló el proceso de portapapeles")?;
        if !status.success() {
            anyhow::bail!("clip.exe terminó con {status}");
        }
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        let mut child = std::process::Command::new("pbcopy")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .context("no se pudo ejecutar pbcopy")?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(text.as_bytes())?;
        }
        let status = child.wait()?;
        if !status.success() {
            anyhow::bail!("pbcopy terminó con {status}");
        }
        Ok(())
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        for program in ["xclip", "xsel", "wl-copy"] {
            let mut cmd = std::process::Command::new(program);
            if program == "xclip" {
                cmd.args(["-selection", "clipboard"]);
            } else if program == "xsel" {
                cmd.args(["--clipboard", "--input"]);
            }
            let mut child = match cmd
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
            {
                Ok(child) => child,
                Err(_) => continue,
            };
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
            let status = child.wait().ok();
            if status.is_some_and(|status| status.success()) {
                return Ok(());
            }
        }
        anyhow::bail!("no se encontró una herramienta de portapapeles (xclip, xsel o wl-copy)")
    }
}

#[allow(dead_code)]
fn _unused_preferences_constant(_: UiPreferences) {}
