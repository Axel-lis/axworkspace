//! Configuración: formularios seguros sobre config.toml propio de AXWorkspace.
use super::super::icons::Icon;
use super::super::theme;
use super::super::widgets::{self, ButtonKind};
use super::mcp_policy_label;
use crate::config::{Assignment, Config, McpPolicy, SkillMode, UiDensity, UiPreferences};
use crate::gui::{
    runtime_label, Action, ConfigRefresh, DirectoryPicker, GuiApp, PendingConfirmation,
    PickerField, SettingsDraft,
};
use crate::runtime::RuntimeKind;
use anyhow::{bail, Result};
use eframe::egui::{self, RichText, Ui};
use std::collections::BTreeMap;
use std::path::PathBuf;

impl SettingsDraft {
    pub(crate) fn to_config(&self, base: &Config) -> Result<Config> {
        let mut cfg = base.clone();
        cfg.root = PathBuf::from(self.root.trim());
        cfg.skills_dir = PathBuf::from(self.skills_dir.trim());
        cfg.state_dir = PathBuf::from(self.state_dir.trim());

        let mut aliases = BTreeMap::new();
        for (workspace, alias) in &self.aliases {
            let workspace = workspace.trim();
            let alias = alias.trim();
            if workspace.is_empty() || alias.is_empty() {
                bail!("cada alias necesita workspace y alias no vacíos");
            }
            if aliases.insert(workspace.to_owned(), alias.to_owned()).is_some() {
                bail!("alias duplicado para workspace «{workspace}»");
            }
        }
        cfg.aliases = aliases;

        let mut favorites: Vec<String> = Vec::new();
        for favorite in &self.favorites {
            let favorite = favorite.trim();
            if favorite.is_empty() {
                bail!("hay un favorito vacío");
            }
            if !favorites.iter().any(|item| item.eq_ignore_ascii_case(favorite)) {
                favorites.push(favorite.to_owned());
            }
        }
        cfg.favorites = favorites;

        cfg.default_runtime = if self.default_runtime == RuntimeKind::Opencode {
            None
        } else {
            Some(self.default_runtime)
        };
        cfg.preferences = UiPreferences {
            density: self.density,
            confirm_sensitive_launch: self.confirm_sensitive_launch,
        };
        cfg.engram.protocol = self.memory_protocol.clone();

        let mut policies = BTreeMap::new();
        for (name, policy) in &self.mcp_policies {
            let name = name.trim();
            if name.is_empty() {
                bail!("hay una política MCP sin nombre");
            }
            policies.insert(name.to_owned(), *policy);
        }
        cfg.mcp_policies = policies;
        cfg.assignments = self.assignments.clone();
        cfg.validate_for_save()?;
        Ok(cfg)
    }

    fn differs_from(&self, cfg: &Config) -> bool {
        self.root != cfg.root.to_string_lossy()
            || self.skills_dir != cfg.skills_dir.to_string_lossy()
            || self.state_dir != cfg.state_dir.to_string_lossy()
            || self.aliases
                != cfg
                    .aliases
                    .iter()
                    .map(|(workspace, alias)| (workspace.clone(), alias.clone()))
                    .collect::<Vec<_>>()
            || self.favorites != cfg.favorites
            || self.mcp_policies != cfg.mcp_policies
            || self.assignments != cfg.assignments
            || self.default_runtime != cfg.effective_runtime()
            || self.density != cfg.preferences.density
            || self.confirm_sensitive_launch != cfg.preferences.confirm_sensitive_launch
            || self.memory_protocol != cfg.engram.protocol
    }
}

impl GuiApp {
    pub(crate) fn settings_is_dirty(&self) -> bool {
        match self.settings_draft.to_config(&self.cfg) {
            Ok(cfg) => cfg != self.cfg,
            Err(_) => self.settings_draft.differs_from(&self.cfg),
        }
    }

    pub(crate) fn sync_settings_draft_if_clean(&mut self) {
        if !self.settings_is_dirty() {
            self.settings_draft = SettingsDraft::from_config(&self.cfg);
        }
    }

    pub(crate) fn save_settings_now(&mut self) {
        match self.settings_draft.to_config(&self.cfg) {
            Ok(new_cfg) => {
                if new_cfg == self.cfg {
                    self.set_status("No hay cambios para guardar en Configuración.", false);
                } else {
                    self.persist_config(
                        new_cfg,
                        "Configuración de AXWorkspace guardada. Actualizando datos…".to_owned(),
                        ConfigRefresh::All,
                    );
                }
            }
            Err(error) => {
                self.set_status(format!("Revisá la configuración antes de guardar: {error:#}"), true)
            }
        }
    }

    fn draft_path_mut(&mut self, field: PickerField) -> &mut String {
        match field {
            PickerField::Root => &mut self.settings_draft.root,
            PickerField::SkillsDir => &mut self.settings_draft.skills_dir,
            PickerField::StateDir => &mut self.settings_draft.state_dir,
        }
    }

    fn path_row(&mut self, ui: &mut Ui, label: &str, field: PickerField, help: &str) {
        ui.label(RichText::new(label).strong().color(theme::TEXT));
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(self.draft_path_mut(field))
                    .desired_width(520.0)
                    .hint_text(help),
            );
            if widgets::action_button(
                ui,
                Some(Icon::Folder),
                "Elegir…",
                ButtonKind::Secondary,
                true,
                0.0,
                "Abrir selector de carpetas",
            )
            .clicked()
            {
                let text = self.draft_path_mut(field).clone();
                let candidate = PathBuf::from(text.trim());
                let start = if candidate.is_dir() {
                    candidate
                } else {
                    candidate
                        .parent()
                        .map(|parent| parent.to_path_buf())
                        .unwrap_or_else(|| PathBuf::from("."))
                };
                self.picker = Some(DirectoryPicker {
                    field,
                    current: start,
                    error: None,
                });
            }
        });
    }

    pub(crate) fn render_picker(&mut self, ctx: &egui::Context, _actions: &mut Vec<Action>) {
        let (field, mut current, old_error) = match &self.picker {
            Some(picker) => (picker.field, picker.current.clone(), picker.error.clone()),
            None => return,
        };
        let title = match field {
            PickerField::Root => "Elegir root de workspaces",
            PickerField::SkillsDir => "Elegir directorio de skills",
            PickerField::StateDir => "Elegir directorio de estado",
        };
        let mut open = true;
        let mut chosen: Option<PathBuf> = None;
        let mut nav_error: Option<String> = None;
        let mut cancelled = false;
        egui::Window::new(title)
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(560.0)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.label(RichText::new("Carpeta actual").small().strong().color(theme::TEXT_MUTED));
                ui.add(
                    egui::Label::new(RichText::new(current.display().to_string()).monospace().color(theme::TEXT))
                        .wrap(),
                );
                if let Some(error) = &old_error {
                    ui.colored_label(theme::ERROR, error);
                }
                if let Some(error) = &nav_error {
                    ui.colored_label(theme::ERROR, error);
                }
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if let Some(parent) = current.parent() {
                        let parent = parent.to_path_buf();
                        if widgets::action_button(
                            ui,
                            Some(Icon::ArrowLeft),
                            "Subir",
                            ButtonKind::Secondary,
                            true,
                            0.0,
                            "Ir a la carpeta padre",
                        )
                        .clicked()
                        {
                            current = parent;
                        }
                    }
                    let valid = current.is_dir();
                    if widgets::action_button(
                        ui,
                        Some(Icon::Check),
                        "Usar esta carpeta",
                        ButtonKind::Primary,
                        valid,
                        0.0,
                        if valid {
                            "Guarda esta ruta en el formulario"
                        } else {
                            "La ruta actual no es un directorio"
                        },
                    )
                    .clicked()
                    {
                        chosen = Some(current.clone());
                    }
                    if widgets::action_button(
                        ui,
                        Some(Icon::Close),
                        "Cancelar",
                        ButtonKind::Ghost,
                        true,
                        0.0,
                        "Cerrar sin cambiar la ruta",
                    )
                    .clicked()
                    {
                        cancelled = true;
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .max_height(300.0)
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        match std::fs::read_dir(&current) {
                            Ok(entries) => {
                                let mut dirs: Vec<PathBuf> = entries
                                    .flatten()
                                    .map(|entry| entry.path())
                                    .filter(|path| path.is_dir())
                                    .collect();
                                dirs.sort();
                                if dirs.is_empty() {
                                    ui.label(RichText::new("Sin subcarpetas.").color(theme::TEXT_MUTED));
                                }
                                for dir in dirs {
                                    let name = dir
                                        .file_name()
                                        .map(|name| name.to_string_lossy().into_owned())
                                        .unwrap_or_else(|| dir.display().to_string());
                                    if ui.button(name).clicked() {
                                        current = dir;
                                        nav_error = None;
                                    }
                                }
                            }
                            Err(error) => {
                                ui.colored_label(
                                    theme::ERROR,
                                    format!("No se pudo listar {}: {error}", current.display()),
                                );
                            }
                        }
                    });
            });

        if cancelled {
            open = false;
        }
        if let Some(path) = chosen {
            match field {
                PickerField::Root => self.settings_draft.root = path.to_string_lossy().into_owned(),
                PickerField::SkillsDir => {
                    self.settings_draft.skills_dir = path.to_string_lossy().into_owned()
                }
                PickerField::StateDir => {
                    self.settings_draft.state_dir = path.to_string_lossy().into_owned()
                }
            }
            self.picker = None;
            self.set_status(
                format!("Carpeta seleccionada: {}. Tocá Guardar para persistir.", path.display()),
                false,
            );
        } else if open {
            self.picker = Some(DirectoryPicker {
                field,
                current,
                error: nav_error.or(old_error),
            });
        } else {
            self.picker = None;
        }
    }

    pub(crate) fn render_settings(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let dirty = self.settings_is_dirty();
        let validation_error = self
            .settings_draft
            .to_config(&self.cfg)
            .err()
            .map(|error| format!("{error:#}"));

        // Guardado siempre accesible: footer fijo fuera del scroll de formularios.
        egui::Panel::bottom("wsx_settings_footer").show(ui, |ui| {
            ui.separator();
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if dirty {
                    widgets::badge(ui, "Cambios sin guardar", theme::WARN);
                } else {
                    widgets::badge(ui, "Sin cambios", theme::SUCCESS);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::action_button(
                        ui,
                        Some(Icon::Check),
                        "Guardar cambios",
                        ButtonKind::Primary,
                        dirty,
                        0.0,
                        "Valida y confirma antes de escribir config.toml (temporal + config.toml.bak)",
                    )
                    .clicked()
                    {
                        if let Some(error) = &validation_error {
                            self.set_status(
                                format!("Revisá la configuración antes de guardar: {error}"),
                                true,
                            );
                        } else if dirty {
                            self.pending_confirmation =
                                Some(PendingConfirmation::SaveSettings);
                        } else {
                            self.set_status("No hay cambios para guardar.", false);
                        }
                    }
                    if widgets::action_button(
                        ui,
                        Some(Icon::History),
                        "Revertir cambios",
                        ButtonKind::Ghost,
                        dirty,
                        0.0,
                        "Descarta los cambios del formulario y vuelve a la configuración guardada",
                    )
                    .clicked()
                    {
                        self.settings_draft = SettingsDraft::from_config(&self.cfg);
                        self.set_status(
                            "Formulario revertido a la configuración guardada.",
                            false,
                        );
                    }
                });
            });
            if let Some(error) = &validation_error {
                ui.colored_label(theme::ERROR, format!("Validación: {error}"));
            }
            ui.add_space(4.0);
        });

        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                widgets::page_header(
                    ui,
                    "Configuración",
                    "Editá únicamente la configuración propia de AXWorkspace. Los cambios se confirman antes de guardar.",
                );
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if widgets::action_button(
                        ui,
                        Some(Icon::File),
                        "Abrir config.toml",
                        ButtonKind::Secondary,
                        true,
                        0.0,
                        "Edición manual avanzada del archivo de configuración",
                    )
                    .clicked()
                    {
                        actions.push(Action::OpenFile(self.config_path.clone()));
                    }
                    if widgets::action_button(
                        ui,
                        Some(Icon::Refresh),
                        "Recargar config",
                        ButtonKind::Ghost,
                        true,
                        0.0,
                        "Vuelve a leer config.toml; pide confirmación si hay cambios sin guardar",
                    )
                    .clicked()
                    {
                        actions.push(Action::ReloadConfig);
                    }
                    if widgets::action_button(
                        ui,
                        Some(Icon::Folder),
                        "Abrir carpeta de estado",
                        ButtonKind::Ghost,
                        true,
                        0.0,
                        "Abre state_dir en el explorador",
                    )
                    .clicked()
                    {
                        actions.push(Action::OpenFolder(self.cfg.state_dir.clone()));
                    }
                });
                ui.add_space(10.0);

                widgets::show_card(ui, theme::SURFACE, false, |ui| {
                    widgets::section_header(
                        ui,
                        Icon::Clock,
                        "Protocolo Engram de cierre",
                        "Opt-in por AXWorkspace; no instala hooks ni escribe memorias desde WSX",
                    );
                    ui.checkbox(
                        &mut self.settings_draft.memory_protocol.enabled,
                        "Preparar directiva de registro al cierre",
                    );
                    ui.add_enabled_ui(self.settings_draft.memory_protocol.enabled, |ui| {
                        ui.checkbox(&mut self.settings_draft.memory_protocol.codex_prompt, "Codex · agregar directiva al prompt inicial");
                        ui.checkbox(&mut self.settings_draft.memory_protocol.opencode_prompt, "OpenCode · agregar directiva al prompt inicial");
                        ui.checkbox(&mut self.settings_draft.memory_protocol.hermes_manifest, "Hermes · incluir directiva solo en el manifiesto (transporte de prompt no verificado)");
                    });
                    ui.label(RichText::new("La directiva pide confirmar el proyecto con mem_current_project y usar mem_session_summary al cierre solo si la sesión actual puede asociarse sin ambigüedad. Activar no equivale a solicitar ni confirmar un registro.").small().color(theme::TEXT_MUTED));
                    ui.label(RichText::new("WSX no observa resultados de tools: confirmación del agente y verificación independiente permanecen pendientes.").small().color(theme::TEXT_FAINT));
                });
                ui.add_space(10.0);

                widgets::show_card(ui, theme::SURFACE, false, |ui| {
                    widgets::section_header(
                        ui,
                        Icon::Folder,
                        "Rutas personales",
                        "Fuera del repositorio; nunca se commitean",
                    );
                    ui.label(RichText::new("Archivo activo").small().strong().color(theme::TEXT_MUTED));
                    ui.add(
                        egui::Label::new(RichText::new(self.config_path.display().to_string()).monospace().color(theme::TEXT_MUTED))
                            .wrap(),
                    );
                    ui.add_space(8.0);
                    self.path_row(ui, "Root de workspaces", PickerField::Root, "Directorio que contiene los repositorios");
                    ui.add_space(6.0);
                    self.path_row(ui, "Directorio de skills", PickerField::SkillsDir, "Contiene carpetas con SKILL.md");
                    ui.add_space(6.0);
                    self.path_row(ui, "Directorio de estado", PickerField::StateDir, "Sesiones y manifiestos locales");
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("OpenCode: ").small().color(theme::TEXT_MUTED),
                    );
                    ui.add(
                        egui::Label::new(RichText::new(self.cfg.opencode_config_path().display().to_string()).monospace().small().color(theme::TEXT_FAINT))
                            .wrap(),
                    );
                    ui.label(RichText::new("Codex: ").small().color(theme::TEXT_MUTED));
                    ui.add(
                        egui::Label::new(RichText::new(self.cfg.codex_config_path().display().to_string()).monospace().small().color(theme::TEXT_FAINT))
                            .wrap(),
                    );
                });
                ui.add_space(10.0);

                widgets::show_card(ui, theme::SURFACE, false, |ui| {
                    widgets::section_header(
                        ui,
                        Icon::Sliders,
                        "Runtime y experiencia",
                        "Preferencias visuales y runtime predeterminado",
                    );
                    egui::ComboBox::from_label("Runtime predeterminado")
                        .selected_text(runtime_label(self.settings_draft.default_runtime))
                        .show_ui(ui, |ui| {
                            for kind in [RuntimeKind::Opencode, RuntimeKind::Codex, RuntimeKind::Hermes] {
                                let available = self
                                    .runtimes
                                    .iter()
                                    .find(|info| info.runtime == kind)
                                    .map(|info| info.available)
                                    .unwrap_or(false);
                                let suffix = if available { "" } else { " (no detectado)" };
                                ui.selectable_value(
                                    &mut self.settings_draft.default_runtime,
                                    kind,
                                    format!("{}{suffix}", runtime_label(kind)),
                                );
                            }
                        });
                    ui.add_space(6.0);
                    ui.label(RichText::new("Densidad visual").color(theme::TEXT_MUTED));
                    let density_options = [
                        (UiDensity::Comfortable, "Cómoda"),
                        (UiDensity::Compact, "Compacta"),
                    ];
                    widgets::segmented(ui, &density_options, &mut self.settings_draft.density);
                    ui.checkbox(
                        &mut self.settings_draft.confirm_sensitive_launch,
                        "Confirmar lanzamientos con perfil sensible (deploy / infrastructure)",
                    );
                    ui.add_space(8.0);
                    ui.label(RichText::new("Favoritos").strong().color(theme::TEXT));
                    if self.settings_draft.favorites.is_empty() {
                        ui.label(RichText::new("Sin favoritos. Marcá la estrella en Workspaces.").color(theme::TEXT_MUTED));
                    }
                    let favorites = self.settings_draft.favorites.clone();
                    let mut remove_favorite: Option<usize> = None;
                    for (index, favorite) in favorites.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(favorite).color(theme::TEXT));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if widgets::icon_button(ui, Icon::Trash, "Quitar favorito", false, true)
                                    .clicked()
                                {
                                    remove_favorite = Some(index);
                                }
                            });
                        });
                    }
                    if let Some(index) = remove_favorite {
                        if index < self.settings_draft.favorites.len() {
                            self.settings_draft.favorites.remove(index);
                        }
                    }
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.settings_draft.new_favorite)
                                .hint_text("Nombre de workspace")
                                .desired_width(260.0),
                        );
                        if widgets::action_button(
                            ui,
                            Some(Icon::Star),
                            "Agregar favorito",
                            ButtonKind::Secondary,
                            true,
                            0.0,
                            "Agrega un workspace detectado a la lista de favoritos",
                        )
                        .clicked()
                        {
                            let wanted = self.settings_draft.new_favorite.trim().to_owned();
                            if let Some(ws) = self.workspaces.iter().find(|ws| {
                                ws.name.eq_ignore_ascii_case(&wanted)
                                    || ws.alias.as_deref().is_some_and(|alias| alias.eq_ignore_ascii_case(&wanted))
                            }) {
                                if !self
                                    .settings_draft
                                    .favorites
                                    .iter()
                                    .any(|favorite| favorite.eq_ignore_ascii_case(&ws.name))
                                {
                                    self.settings_draft.favorites.push(ws.name.clone());
                                }
                                self.settings_draft.new_favorite.clear();
                            } else {
                                self.set_status(
                                    format!("No se encontró el workspace «{wanted}» entre los detectados."),
                                    true,
                                );
                            }
                        }
                    });
                });
                ui.add_space(10.0);

                widgets::show_card(ui, theme::SURFACE, false, |ui| {
                    widgets::section_header(
                        ui,
                        Icon::Code,
                        "Aliases",
                        "Nombre visible por workspace en listas y contexto",
                    );
                    let mut remove_alias: Option<usize> = None;
                    for index in 0..self.settings_draft.aliases.len() {
                        let (workspace, alias) = &mut self.settings_draft.aliases[index];
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(workspace).desired_width(220.0));
                            ui.label("→");
                            ui.add(egui::TextEdit::singleline(alias).desired_width(180.0));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if widgets::icon_button(ui, Icon::Trash, "Quitar alias", false, true)
                                    .clicked()
                                {
                                    remove_alias = Some(index);
                                }
                            });
                        });
                    }
                    if let Some(index) = remove_alias {
                        if index < self.settings_draft.aliases.len() {
                            self.settings_draft.aliases.remove(index);
                        }
                    }
                    if self.settings_draft.aliases.is_empty() {
                        ui.label(RichText::new("Sin aliases configurados.").color(theme::TEXT_MUTED));
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.settings_draft.new_alias_workspace)
                                .hint_text("Workspace")
                                .desired_width(220.0),
                        );
                        ui.label("→");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.settings_draft.new_alias_value)
                                .hint_text("Alias visible")
                                .desired_width(180.0),
                        );
                        if widgets::action_button(
                            ui,
                            Some(Icon::Plus),
                            "Agregar alias",
                            ButtonKind::Secondary,
                            true,
                            0.0,
                            "Agrega el alias al formulario; se guarda con Guardar cambios",
                        )
                        .clicked()
                        {
                            let workspace = self.settings_draft.new_alias_workspace.trim().to_owned();
                            let alias = self.settings_draft.new_alias_value.trim().to_owned();
                            if workspace.is_empty() || alias.is_empty() {
                                self.set_status("Completá workspace y alias para agregar el alias.", true);
                            } else if self
                                .settings_draft
                                .aliases
                                .iter()
                                .any(|(existing, _)| existing.eq_ignore_ascii_case(&workspace))
                            {
                                self.set_status(format!("Ya existe un alias para «{workspace}». Editá la fila existente."), true);
                            } else {
                                self.settings_draft.aliases.push((workspace, alias));
                                self.settings_draft.new_alias_workspace.clear();
                                self.settings_draft.new_alias_value.clear();
                            }
                        }
                    });
                });
                ui.add_space(10.0);

                widgets::show_card(ui, theme::SURFACE, false, |ui| {
                    widgets::section_header(
                        ui,
                        Icon::Sparkles,
                        "Asociaciones de skills",
                        "Required, bajo demanda o deshabilitada por workspace",
                    );
                    let mut remove_assignment: Option<usize> = None;
                    for index in 0..self.settings_draft.assignments.len() {
                        let assignment = &mut self.settings_draft.assignments[index];
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&assignment.skill).strong().color(theme::TEXT));
                                ui.label(
                                    RichText::new(format!(
                                        "{} · modo {}",
                                        assignment.workspace.as_deref().unwrap_or("General"),
                                        assignment.mode
                                    ))
                                    .small()
                                    .color(theme::TEXT_MUTED),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if widgets::icon_button(ui, Icon::Trash, "Quitar asociación del formulario", false, true)
                                    .clicked()
                                {
                                    remove_assignment = Some(index);
                                }
                            });
                        });
                        ui.horizontal(|ui| {
                            egui::ComboBox::from_id_salt(format!("ax_mode_{index}"))
                                .selected_text(assignment.mode.label())
                                .show_ui(ui, |ui| {
                                    for mode in SkillMode::ALL {
                                        ui.selectable_value(&mut assignment.mode, mode, mode.label());
                                    }
                                });
                            ui.label("Rol");
                            ui.add(
                                egui::TextEdit::singleline(&mut assignment.role)
                                    .desired_width(220.0)
                                    .hint_text("Rol (opcional)"),
                            );
                            ui.checkbox(&mut assignment.infrastructure, "Infraestructura");
                        });
                        ui.separator();
                    }
                    if let Some(index) = remove_assignment {
                        if index < self.settings_draft.assignments.len() {
                            self.settings_draft.assignments.remove(index);
                        }
                    }
                    if self.settings_draft.assignments.is_empty() {
                        ui.label(RichText::new("Sin asociaciones configuradas.").color(theme::TEXT_MUTED));
                    }
                    ui.add_space(6.0);
                    ui.label(RichText::new("Agregar asociación").strong().color(theme::TEXT));
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.settings_draft.new_assignment_skill)
                                .hint_text("Carpeta o nombre de skill")
                                .desired_width(240.0),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut self.settings_draft.new_assignment_workspace)
                                .hint_text("Workspace (vacío = general)")
                                .desired_width(220.0),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.settings_draft.new_assignment_role)
                                .hint_text("Rol (opcional)")
                                .desired_width(240.0),
                        );
                        ui.checkbox(
                            &mut self.settings_draft.new_assignment_infrastructure,
                            "Infraestructura",
                        );
                    });
                    let mode_options = [
                        (SkillMode::Required, "Requerida"),
                        (SkillMode::OnDemand, "Bajo demanda"),
                        (SkillMode::Disabled, "Deshabilitada"),
                    ];
                    widgets::segmented(
                        ui,
                        &mode_options,
                        &mut self.settings_draft.new_assignment_mode,
                    );
                    if widgets::action_button(
                        ui,
                        Some(Icon::Plus),
                        "Agregar al formulario",
                        ButtonKind::Secondary,
                        true,
                        0.0,
                        "Agrega la asociación al formulario; se persiste con Guardar cambios",
                    )
                    .clicked()
                    {
                        let skill = self.settings_draft.new_assignment_skill.trim().to_owned();
                        if skill.is_empty() {
                            self.set_status("Indicá una skill para agregar la asociación.", true);
                        } else {
                            let workspace_text = self
                                .settings_draft
                                .new_assignment_workspace
                                .trim()
                                .to_owned();
                            self.settings_draft.assignments.push(Assignment {
                                skill,
                                workspace: if workspace_text.is_empty() {
                                    None
                                } else {
                                    Some(workspace_text)
                                },
                                role: self.settings_draft.new_assignment_role.trim().to_owned(),
                                infrastructure: self.settings_draft.new_assignment_infrastructure,
                                note: String::new(),
                                mode: self.settings_draft.new_assignment_mode,
                            });
                            self.settings_draft.new_assignment_skill.clear();
                            self.settings_draft.new_assignment_workspace.clear();
                            self.settings_draft.new_assignment_role.clear();
                        }
                    }
                });
                ui.add_space(10.0);

                widgets::show_card(ui, theme::SURFACE, false, |ui| {
                    widgets::section_header(
                        ui,
                        Icon::Plug,
                        "Políticas MCP",
                        "Solo config.toml de AXWorkspace; nunca opencode.json",
                    );
                    let mut names: Vec<String> = self.settings_draft.mcp_policies.keys().cloned().collect();
                    for info in &self.mcps {
                        if !names.iter().any(|name| name.eq_ignore_ascii_case(&info.name)) {
                            names.push(info.name.clone());
                        }
                    }
                    names.sort();
                    if names.is_empty() {
                        ui.label(RichText::new("Sin políticas MCP.").color(theme::TEXT_MUTED));
                    }
                    for name in names {
                        let mut policy = self
                            .settings_draft
                            .mcp_policies
                            .get(&name)
                            .copied()
                            .unwrap_or(McpPolicy::OnDemand);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&name).strong().color(theme::TEXT));
                            ui.label(
                                RichText::new(mcp_policy_label(policy))
                                    .small()
                                    .color(theme::TEXT_MUTED),
                            );
                        });
                        let options = [
                            (McpPolicy::Base, "Base"),
                            (McpPolicy::OnDemand, "Bajo demanda"),
                            (McpPolicy::Disabled, "Deshabilitada"),
                        ];
                        if widgets::segmented(ui, &options, &mut policy) {
                            self.settings_draft
                                .mcp_policies
                                .insert(name.clone(), policy);
                        }
                        ui.separator();
                    }
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.settings_draft.new_mcp_name)
                                .hint_text("Nombre del MCP")
                                .desired_width(220.0),
                        );
                        if widgets::action_button(
                            ui,
                            Some(Icon::Plus),
                            "Agregar política",
                            ButtonKind::Secondary,
                            true,
                            0.0,
                            "Agrega la política al formulario; se guarda con Guardar cambios",
                        )
                        .clicked()
                        {
                            let name = self.settings_draft.new_mcp_name.trim().to_owned();
                            if name.is_empty() {
                                self.set_status("Indicá el nombre del MCP para agregar la política.", true);
                            } else {
                                let policy = self.settings_draft.new_mcp_policy;
                                self.settings_draft.mcp_policies.insert(name, policy);
                                self.settings_draft.new_mcp_name.clear();
                            }
                        }
                    });
                    let new_policy_options = [
                        (McpPolicy::Base, "Base"),
                        (McpPolicy::OnDemand, "Bajo demanda"),
                        (McpPolicy::Disabled, "Deshabilitada"),
                    ];
                    widgets::segmented(
                        ui,
                        &new_policy_options,
                        &mut self.settings_draft.new_mcp_policy,
                    );
                });
                ui.add_space(10.0);

                ui.add_space(10.0);
                egui::CollapsingHeader::new("Avanzado")
                    .default_open(false)
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("La edición manual de TOML queda disponible abriendo el archivo. AXWorkspace nunca expone secretos ni modifica configuraciones globales de terceros.")
                                .color(theme::TEXT_MUTED),
                        );
                        ui.horizontal_wrapped(|ui| {
                            if widgets::action_button(
                                ui,
                                Some(Icon::File),
                                "Abrir config.toml",
                                ButtonKind::Secondary,
                                true,
                                0.0,
                                "Abre el TOML con la aplicación asociada",
                            )
                            .clicked()
                            {
                                actions.push(Action::OpenFile(self.config_path.clone()));
                            }
                            if let Some(parent) = self.config_path.parent() {
                                if widgets::action_button(
                                    ui,
                                    Some(Icon::Folder),
                                    "Abrir carpeta de configuración",
                                    ButtonKind::Ghost,
                                    true,
                                    0.0,
                                    "Abre el directorio que contiene config.toml",
                                )
                                .clicked()
                                {
                                    actions.push(Action::OpenFolder(parent.to_path_buf()));
                                }
                            }
                        });
                    });
            });
    }
}

