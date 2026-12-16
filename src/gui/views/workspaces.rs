//! Pantalla Workspaces: resumen, lista compacta, favoritos/recientes y detalle accionable.
use super::super::icons::{paint, paint_filled, Icon};
use super::super::theme;
use super::super::widgets::{self, ButtonKind};
use super::{github_url, workspace_assignments};
use crate::config::{McpPolicy, SkillMode};
use crate::context::{assignment_matches, Complexity, Profile};
use crate::gui::{runtime_label, Action, GuiApp};
use crate::registry::Workspace;
use crate::runtime::RuntimeKind;
use crate::session::SessionRecord;
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Margin, RichText, Sense, Stroke, Ui};

impl GuiApp {
    pub(crate) fn recent_workspace_names(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for record in &self.sessions {
            let exists = self.workspaces.iter().any(|ws| {
                ws.name.eq_ignore_ascii_case(&record.workspace)
                    || ws
                        .alias
                        .as_deref()
                        .is_some_and(|alias| alias.eq_ignore_ascii_case(&record.workspace))
            });
            if exists
                && !out
                    .iter()
                    .any(|name| name.eq_ignore_ascii_case(&record.workspace))
            {
                out.push(record.workspace.clone());
            }
        }
        out
    }

    fn is_favorite(&self, workspace: &Workspace) -> bool {
        self.cfg
            .favorites
            .iter()
            .any(|name| name.eq_ignore_ascii_case(&workspace.name))
    }

    fn summary_card(&self, ui: &mut Ui, icon: Icon, value: String, label: &str, detail: String) {
        widgets::show_card(ui, theme::SURFACE, false, |ui| {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), Sense::hover());
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(9), theme::accent_dim());
                paint(ui.painter(), rect.shrink(8.0), icon, theme::ACCENT_LIGHT);
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(value).strong().size(17.0).color(theme::TEXT));
                        ui.label(RichText::new(label).small().strong().color(theme::TEXT_MUTED));
                    });
                    ui.label(RichText::new(detail).small().color(theme::TEXT_FAINT));
                });
            });
        });
    }

    fn workspace_row(&self, ui: &mut Ui, ws: &Workspace, recent: bool, actions: &mut Vec<Action>) {
        let selected = self.selected_workspace.as_deref() == Some(ws.name.as_str());
        let favorite = self.is_favorite(ws);
        let height = if self.cfg.preferences.density == crate::config::UiDensity::Compact {
            52.0
        } else {
            60.0
        };
        let width = ui.available_width().max(280.0);
        let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), Sense::click());
        let star_rect = egui::Rect::from_min_size(
            egui::pos2(rect.max.x - 42.0, rect.center().y - 16.0),
            egui::vec2(32.0, 32.0),
        );
        let star_response = ui.interact(
            star_rect,
            egui::Id::unique(("ax_favorite", ws.name.clone())),
            Sense::click(),
        );
        if star_response.clicked() {
            actions.push(Action::ToggleFavorite(ws.name.clone()));
        } else if response.clicked() {
            actions.push(Action::SelectWorkspace(ws.name.clone()));
        }

        let painter = ui.painter();
        let fill = if selected {
            theme::accent_dim()
        } else if response.hovered() {
            theme::SURFACE_RAISED
        } else {
            theme::SURFACE
        };
        painter.rect_filled(rect, CornerRadius::same(9), fill);
        painter.rect_stroke(
            rect,
            CornerRadius::same(9),
            Stroke::new(
                1.0,
                if selected {
                    theme::ACCENT
                } else {
                    theme::BORDER_SOFT
                },
            ),
            egui::StrokeKind::Inside,
        );
        if selected {
            painter.rect_filled(
                egui::Rect::from_min_size(rect.min, egui::vec2(3.0, rect.height())),
                CornerRadius::same(2),
                theme::ACCENT,
            );
        }

        let branch_icon_rect = egui::Rect::from_min_size(
            egui::pos2(rect.min.x + 12.0, rect.min.y + 10.0),
            egui::vec2(20.0, 20.0),
        );
        paint(painter, branch_icon_rect, Icon::Branch, theme::TEXT_MUTED);

        let title = match &ws.alias {
            Some(alias) => format!("{} · {}", ws.name, alias),
            None => ws.name.clone(),
        };
        let title_font = FontId::proportional(14.0);
        let right_limit = rect.max.x - 54.0;
        widgets::paint_left_text(
            painter,
            rect.min.x + 40.0,
            rect.min.y + 20.0,
            &title,
            title_font.clone(),
            theme::TEXT,
            (right_limit - (rect.min.x + 40.0)).max(40.0),
        );

        let state = if ws.dirty { "dirty" } else { "clean" };
        let mut detail = format!("{} · {state}", ws.branch);
        if !ws.stack.is_empty() {
            detail.push_str(" · ");
            detail.push_str(&ws.stack.join(", "));
        }
        if recent {
            detail.push_str(" · reciente");
        }
        widgets::paint_left_text(
            painter,
            rect.min.x + 40.0,
            rect.min.y + height - 16.0,
            &detail,
            FontId::proportional(11.5),
            if ws.dirty {
                theme::WARN
            } else {
                theme::TEXT_MUTED
            },
            (right_limit - (rect.min.x + 40.0)).max(40.0),
        );

        if ws.dirty {
            let font = FontId::proportional(11.0);
            let label = "dirty";
            let text_width = painter
                .layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE)
                .size()
                .x;
            let badge_rect = egui::Rect::from_min_size(
                egui::pos2(rect.max.x - 118.0, rect.center().y - 10.0),
                egui::vec2(text_width + 14.0, 20.0),
            );
            painter.rect_filled(badge_rect, CornerRadius::same(255), theme::tint(theme::WARN, 30));
            painter.text(
                badge_rect.center(),
                Align2::CENTER_CENTER,
                label,
                font,
                theme::WARN,
            );
        }

        let star_inner = star_rect.shrink(6.0);
        paint_filled(
            painter,
            star_inner,
            Icon::Star,
            if favorite { theme::WARN } else { theme::TEXT_MUTED },
            favorite,
        );
        if star_response.hovered() {
            let _ = star_response.on_hover_text(if favorite {
                "Quitar de favoritos"
            } else {
                "Agregar a favoritos"
            });
        }
        ui.add_space(5.0);
    }

    pub(crate) fn render_workspaces(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        widgets::page_header(
            ui,
            "Workspaces",
            "Tus repositorios Git detectados. Seleccioná uno para ver el detalle y lanzar una sesión.",
        );
        ui.add_space(8.0);

        let connected_mcps = self
            .mcps
            .iter()
            .filter(|info| info.status == crate::mcp::McpStatus::Connected)
            .count();
        let available_runtimes = self.runtimes.iter().filter(|info| info.available).count();
        ui.columns(4, |cols| {
            self.summary_card(
                &mut cols[0],
                Icon::Grid,
                self.workspaces.len().to_string(),
                "Workspaces",
                "repos Git detectados".to_owned(),
            );
            self.summary_card(
                &mut cols[1],
                Icon::Sparkles,
                self.skills.len().to_string(),
                "Skills",
                "con SKILL.md válido".to_owned(),
            );
            let mcp_detail = if self.mcps.is_empty() {
                "sin verificar".to_owned()
            } else {
                format!("{connected_mcps} conectados")
            };
            self.summary_card(
                &mut cols[2],
                Icon::Plug,
                self.mcps.len().to_string(),
                "MCPs",
                mcp_detail,
            );
            self.summary_card(
                &mut cols[3],
                Icon::Cpu,
                available_runtimes.to_string(),
                "Runtimes",
                "detectados en PATH".to_owned(),
            );
        });
        ui.add_space(12.0);

        if let Some(error) = &self.core_error {
            ui.colored_label(theme::ERROR, error);
            ui.add_space(6.0);
        }
        if self.workspaces.is_empty() {
            if self.core_rx.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Cargando workspaces…");
                });
            } else {
                widgets::empty_state(
                    ui,
                    Icon::Grid,
                    "Sin workspaces detectados",
                    "Revisá el root configurado en Configuración o tocá Actualizar.",
                );
            }
            return;
        }

        let query = self.search.trim().to_lowercase();
        let recent = self.recent_workspace_names();
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                if !query.is_empty() {
                    let names = self.filtered_workspace_names();
                    let filtered: Vec<&Workspace> = self
                        .workspaces
                        .iter()
                        .filter(|ws| names.contains(&ws.name))
                        .collect();
                    ui.label(
                        RichText::new(format!(
                            "{} de {} workspaces",
                            filtered.len(),
                            self.workspaces.len()
                        ))
                        .small()
                        .color(theme::TEXT_MUTED),
                    );
                    ui.add_space(6.0);
                    if filtered.is_empty() {
                        widgets::empty_state(
                            ui,
                            Icon::Search,
                            "Sin resultados",
                            "Probá con otro término de búsqueda.",
                        );
                    }
                    for ws in filtered {
                        let is_recent = recent
                            .iter()
                            .any(|name| name.eq_ignore_ascii_case(&ws.name));
                        self.workspace_row(ui, ws, is_recent, actions);
                    }
                    return;
                }

                let favorites: Vec<&Workspace> = self
                    .workspaces
                    .iter()
                    .filter(|ws| self.is_favorite(ws))
                    .collect();
                if !favorites.is_empty() {
                    widgets::section_header(ui, Icon::Star, "Favoritos", "Acceso rápido a tus proyectos principales");
                    for ws in favorites {
                        self.workspace_row(ui, ws, false, actions);
                    }
                    ui.add_space(8.0);
                }

                let recent_workspaces: Vec<&Workspace> = recent
                    .iter()
                    .filter_map(|name| {
                        self.workspaces
                            .iter()
                            .find(|ws| ws.name.eq_ignore_ascii_case(name) && !self.is_favorite(ws))
                    })
                    .take(5)
                    .collect();
                if !recent_workspaces.is_empty() {
                    widgets::section_header(
                        ui,
                        Icon::History,
                        "Recientes",
                        "Según el historial real de sesiones lanzadas",
                    );
                    for ws in recent_workspaces {
                        self.workspace_row(ui, ws, true, actions);
                    }
                    ui.add_space(8.0);
                }

                widgets::section_header(ui, Icon::Grid, "Todos los workspaces", "Lista compacta bajo el root configurado");
                for ws in &self.workspaces {
                    let is_recent =
                        recent.iter().any(|name| name.eq_ignore_ascii_case(&ws.name));
                    self.workspace_row(ui, ws, is_recent, actions);
                }
            });
    }

    fn skill_chip(&self, ui: &mut Ui, label: String, available: bool, color: Color32) {
        let shown = if available {
            label
        } else {
            format!("{label} (no encontrada)")
        };
        widgets::badge(ui, &shown, color);
    }

    pub(crate) fn workspace_detail(
        &mut self,
        ui: &mut Ui,
        ws: &Workspace,
        actions: &mut Vec<Action>,
    ) {
        let form_before = (
            self.launch_runtime,
            self.launch_complexity,
            self.launch_profile,
            self.launch_task.clone(),
        );
        let favorite = self.is_favorite(ws);
        let assignments: Vec<crate::config::Assignment> = workspace_assignments(&self.cfg, ws)
            .into_iter()
            .cloned()
            .collect();
        let github = ws.remote.as_deref().and_then(github_url);
        let owned_ws = ws.clone();

        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(40.0, 40.0), Sense::hover());
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(11), theme::accent_dim());
                    paint(ui.painter(), rect.shrink(10.0), Icon::Folder, theme::ACCENT_LIGHT);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&owned_ws.name).strong().size(18.0).color(theme::TEXT));
                        if let Some(alias) = &owned_ws.alias {
                            ui.label(RichText::new(format!("Alias: {alias}")).small().color(theme::TEXT_MUTED));
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::icon_button(
                            ui,
                            Icon::Star,
                            if favorite {
                                "Quitar de favoritos"
                            } else {
                                "Agregar a favoritos"
                            },
                            favorite,
                            true,
                        )
                        .clicked()
                        {
                            actions.push(Action::ToggleFavorite(owned_ws.name.clone()));
                        }
                    });
                });
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(RichText::new(owned_ws.path.display().to_string()).monospace().color(theme::TEXT_MUTED))
                        .wrap(),
                );
                ui.add_space(10.0);

                ui.horizontal_wrapped(|ui| {
                    if widgets::action_button(
                        ui,
                        Some(Icon::Terminal),
                        "Abrir terminal",
                        ButtonKind::Secondary,
                        true,
                        0.0,
                        "Abre una terminal nueva en este workspace",
                    )
                    .clicked()
                    {
                        actions.push(Action::OpenShell(owned_ws.name.clone()));
                    }
                    if widgets::action_button(
                        ui,
                        Some(Icon::Folder),
                        "Abrir carpeta",
                        ButtonKind::Secondary,
                        true,
                        0.0,
                        "Abre el directorio en el explorador",
                    )
                    .clicked()
                    {
                        actions.push(Action::OpenFolder(owned_ws.path.clone()));
                    }
                    if widgets::action_button(
                        ui,
                        Some(Icon::Code),
                        "Abrir en VS Code",
                        ButtonKind::Secondary,
                        true,
                        0.0,
                        "Abre este workspace en Visual Studio Code",
                    )
                    .clicked()
                    {
                        actions.push(Action::OpenVsCode(owned_ws.path.clone()));
                    }
                    let github_enabled = github.is_some();
                    if widgets::action_button(
                        ui,
                        Some(Icon::Globe),
                        "Abrir GitHub",
                        ButtonKind::Secondary,
                        github_enabled,
                        0.0,
                        if github_enabled {
                            "Abre el repositorio remoto en el navegador"
                        } else {
                            "Sin remote de GitHub detectado en este workspace"
                        },
                    )
                    .clicked()
                    {
                        if let Some(url) = &github {
                            actions.push(Action::OpenUrl(url.clone()));
                        }
                    }
                });

                ui.add_space(12.0);
                widgets::section_header(ui, Icon::Branch, "Git y entorno", "");
                widgets::show_card(ui, theme::SURFACE, false, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        widgets::badge(
                            ui,
                            &owned_ws.branch,
                            theme::ACCENT_LIGHT,
                        );
                        if owned_ws.dirty {
                            widgets::badge(ui, "dirty · cambios sin commitear", theme::WARN);
                        } else {
                            widgets::badge(ui, "clean", theme::SUCCESS);
                        }
                        widgets::badge(
                            ui,
                            &format!("{} worktree(s)", owned_ws.worktrees),
                            theme::TEXT_MUTED,
                        );
                    });
                    if let Some(remote) = &owned_ws.remote {
                        ui.add_space(4.0);
                        ui.label(RichText::new("Remote").small().strong().color(theme::TEXT_MUTED));
                        ui.add(egui::Label::new(RichText::new(remote).monospace().small().color(theme::TEXT_MUTED)).wrap());
                    }
                    ui.add_space(4.0);
                    ui.label(RichText::new("Stack detectado").small().strong().color(theme::TEXT_MUTED));
                    if owned_ws.stack.is_empty() {
                        ui.label(RichText::new("Sin marcadores de stack").color(theme::TEXT_FAINT));
                    } else {
                        ui.horizontal_wrapped(|ui| {
                            for item in &owned_ws.stack {
                                widgets::badge(ui, item, theme::TEXT_MUTED);
                            }
                        });
                    }
                });

                ui.add_space(12.0);
                widgets::section_header(ui, Icon::Sparkles, "Skills del workspace", "Según las asociaciones de AXWorkspace");
                widgets::show_card(ui, theme::SURFACE, false, |ui| {
                    let mut required_any = false;
                    let mut on_demand_any = false;
                    let mut disabled_any = false;
                    for assignment in &assignments {
                        let skill = self.skills.iter().find(|skill| {
                            skill.dir_name.eq_ignore_ascii_case(&assignment.skill)
                                || skill.name.eq_ignore_ascii_case(&assignment.skill)
                        });
                        let label = skill
                            .map(|skill| skill.name.clone())
                            .unwrap_or_else(|| assignment.skill.clone());
                        match assignment.mode {
                            SkillMode::Required => {
                                required_any = true;
                                ui.horizontal_wrapped(|ui| {
                                    self.skill_chip(ui, format!("Requerida · {label}"), skill.is_some(), theme::ACCENT_LIGHT);
                                    if !assignment.role.is_empty() {
                                        ui.label(RichText::new(&assignment.role).small().color(theme::TEXT_MUTED));
                                    }
                                });
                            }
                            SkillMode::OnDemand => {
                                on_demand_any = true;
                                ui.horizontal_wrapped(|ui| {
                                    self.skill_chip(ui, format!("Bajo demanda · {label}"), skill.is_some(), theme::TEXT_MUTED);
                                });
                            }
                            SkillMode::Disabled => {
                                disabled_any = true;
                                ui.horizontal_wrapped(|ui| {
                                    self.skill_chip(ui, format!("Deshabilitada · {label}"), skill.is_some(), theme::ERROR);
                                });
                            }
                        }
                    }
                    if !required_any {
                        ui.label(RichText::new("Sin skills requeridas asignadas.").color(theme::TEXT_MUTED));
                    }
                    if !on_demand_any && !disabled_any {
                        ui.label(
                            RichText::new("Las demás skills detectadas quedan disponibles bajo demanda en la sesión.")
                                .small()
                                .color(theme::TEXT_FAINT),
                        );
                    }
                });

                ui.add_space(12.0);
                widgets::section_header(ui, Icon::Plug, "MCPs disponibles para la sesión", "Políticas efectivas de AXWorkspace");
                widgets::show_card(ui, theme::SURFACE, false, |ui| {
                    if self.mcps.is_empty() {
                        if self.cfg.mcp_policies.is_empty() {
                            ui.label(RichText::new("Sin políticas MCP configuradas.").color(theme::TEXT_MUTED));
                        } else {
                            ui.horizontal_wrapped(|ui| {
                                for (name, policy) in &self.cfg.mcp_policies {
                                    let color = match policy {
                                        McpPolicy::Base => theme::SUCCESS,
                                        McpPolicy::OnDemand => theme::TEXT_MUTED,
                                        McpPolicy::Disabled => theme::ERROR,
                                    };
                                    widgets::badge(ui, &format!("{name} · {}", super::mcp_policy_label(*policy)), color);
                                }
                            });
                        }
                    } else {
                        for policy in [McpPolicy::Base, McpPolicy::OnDemand, McpPolicy::Disabled] {
                            let names: Vec<String> = self
                                .mcps
                                .iter()
                                .filter(|info| info.policy == policy)
                                .map(|info| info.name.clone())
                                .collect();
                            ui.horizontal_wrapped(|ui| {
                                let color = match policy {
                                    McpPolicy::Base => theme::SUCCESS,
                                    McpPolicy::OnDemand => theme::TEXT_MUTED,
                                    McpPolicy::Disabled => theme::ERROR,
                                };
                                widgets::badge(ui, super::mcp_policy_label(policy), color);
                                if names.is_empty() {
                                    ui.label(RichText::new("ninguno").small().color(theme::TEXT_FAINT));
                                } else {
                                    for name in names {
                                        widgets::badge(ui, &name, theme::TEXT_MUTED);
                                    }
                                }
                            });
                        }
                    }
                });

                let infrastructure: Vec<_> = self
                    .cfg
                    .assignments
                    .iter()
                    .filter(|assignment| {
                        assignment.infrastructure
                            && assignment.mode != SkillMode::Disabled
                            && (assignment.workspace.is_none()
                                || assignment_matches(&owned_ws, assignment.workspace.as_deref()))
                    })
                    .collect();
                if !infrastructure.is_empty() {
                    ui.add_space(12.0);
                    widgets::section_header(ui, Icon::Shield, "Infraestructura", "Conocimiento asociado; requiere autorización explícita por operación");
                    widgets::show_card(ui, theme::SURFACE, false, |ui| {
                        for assignment in infrastructure {
                            ui.horizontal_wrapped(|ui| {
                                widgets::badge(ui, &assignment.skill, theme::WARN);
                                if !assignment.role.is_empty() {
                                    ui.label(RichText::new(&assignment.role).color(theme::TEXT_MUTED));
                                }
                                widgets::badge(ui, "autorización explícita", theme::WARN);
                            });
                            if !assignment.note.is_empty() {
                                ui.label(RichText::new(&assignment.note).small().color(theme::TEXT_FAINT));
                            }
                        }
                    });
                }

                ui.add_space(12.0);
                widgets::section_header(ui, Icon::Play, "Iniciar sesión", "Configurá runtime, complejidad, perfil y tarea");
                widgets::show_card(ui, theme::SURFACE, false, |ui| {
                    egui::ComboBox::from_label("Runtime")
                        .selected_text(runtime_label(self.launch_runtime))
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
                                    &mut self.launch_runtime,
                                    kind,
                                    format!("{}{suffix}", runtime_label(kind)),
                                );
                            }
                        });
                    egui::ComboBox::from_label("Complejidad")
                        .selected_text(self.launch_complexity.to_string())
                        .show_ui(ui, |ui| {
                            for complexity in [Complexity::Fast, Complexity::Standard, Complexity::Deep] {
                                ui.selectable_value(
                                    &mut self.launch_complexity,
                                    complexity,
                                    complexity.to_string(),
                                );
                            }
                        });
                    egui::ComboBox::from_label("Perfil")
                        .selected_text(self.launch_profile.to_string())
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
                    ui.label(RichText::new("Tarea (opcional)").color(theme::TEXT_MUTED));
                    ui.add(
                        egui::TextEdit::multiline(&mut self.launch_task)
                            .desired_rows(3)
                            .hint_text("Describí el objetivo de la sesión…")
                            .desired_width(f32::INFINITY),
                    );
                    if matches!(self.launch_profile, Profile::Deploy | Profile::Infrastructure) {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("Perfil sensible: el manifiesto no autoriza operaciones remotas ni cambios productivos.")
                                .color(theme::WARN),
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
                    let request = crate::gui::LaunchRequest {
                        workspace: owned_ws.name.clone(),
                        runtime: self.launch_runtime,
                        complexity: self.launch_complexity,
                        profile: self.launch_profile,
                        task,
                    };
                    ui.horizontal_wrapped(|ui| {
                        if widgets::action_button(
                            ui,
                            Some(Icon::Eye),
                            "Previsualizar contexto",
                            ButtonKind::Secondary,
                            true,
                            0.0,
                            "Resuelve el manifiesto sin lanzar el agente",
                        )
                        .clicked()
                        {
                            actions.push(Action::Preview(request.clone()));
                        }
                        if widgets::action_button(
                            ui,
                            Some(Icon::Play),
                            "Iniciar sesión",
                            ButtonKind::Primary,
                            true,
                            190.0,
                            "Lanza el runtime en una consola nueva con el manifiesto WSX",
                        )
                        .clicked()
                        {
                            actions.push(Action::Launch(request.clone()));
                        }
                    });

                    if let Some(preview) = &self.preview {
                        if preview.manifest.workspace.name.eq_ignore_ascii_case(&owned_ws.name) {
                            ui.add_space(10.0);
                            ui.separator();
                            ui.add_space(6.0);
                            ui.label(RichText::new("Contexto resuelto").strong().color(theme::TEXT));
                            let manifest = &preview.manifest;
                            ui.label(
                                RichText::new(format!(
                                    "{} · {} / {} · {} skills requeridas · {} opcionales{}",
                                    manifest.runtime,
                                    manifest.profile,
                                    manifest.complexity,
                                    manifest.skills.required.len(),
                                    manifest.skills.optional.len(),
                                    if manifest.skills.disabled.is_empty() {
                                        String::new()
                                    } else {
                                        format!(" · {} deshabilitadas", manifest.skills.disabled.len())
                                    }
                                ))
                                .color(theme::TEXT_MUTED),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "MCP base: {} · bajo demanda: {} · deshabilitados: {}",
                                    join_names(&manifest.mcp_servers.base),
                                    join_names(&manifest.mcp_servers.on_demand),
                                    join_names(&manifest.mcp_servers.disabled)
                                ))
                                .small()
                                .color(theme::TEXT_MUTED),
                            );
                            if widgets::action_button(
                                ui,
                                Some(Icon::Copy),
                                "Copiar manifiesto JSON",
                                ButtonKind::Ghost,
                                true,
                                0.0,
                                "Copia el JSON completo al portapapeles",
                            )
                            .clicked()
                            {
                                actions.push(Action::CopyText(preview.json.clone()));
                            }
                            egui::CollapsingHeader::new("Ver JSON del manifiesto")
                                .default_open(false)
                                .show(ui, |ui| {
                                    egui::ScrollArea::both()
                                        .max_height(280.0)
                                        .auto_shrink(false)
                                        .show(ui, |ui| {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&preview.json)
                                                        .monospace()
                                                        .color(theme::TEXT_MUTED),
                                                )
                                                .wrap(),
                                            );
                                        });
                                });
                        }
                    }
                });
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
        let _ = Margin::ZERO;
        let _records: &[SessionRecord] = &[];
    }
}

fn join_names(values: &[String]) -> String {
    if values.is_empty() {
        "ninguno".to_owned()
    } else {
        values.join(", ")
    }
}
