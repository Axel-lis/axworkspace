//! Biblioteca de Skills: búsqueda, filtros, asociaciones y documentación renderizada.
use super::super::icons::{paint, Icon};
use super::super::theme;
use super::super::widgets::{self, ButtonKind};
use super::{render_markdown, skill_assignments, skill_categories, SkillFilter};
use crate::config::SkillMode;
use crate::gui::{Action, GuiApp, SkillAssignmentRequest, SkillDocCache};
use crate::registry::Skill;
use eframe::egui::{self, Color32, CornerRadius, FontId, RichText, Sense, Stroke, Ui};

impl GuiApp {
    pub(crate) fn remove_assignment_now(&mut self, index: usize) {
        if index >= self.cfg.assignments.len() {
            self.set_status("La asociación ya no existe en la configuración actual.", true);
            return;
        }
        let removed = self.cfg.assignments[index].clone();
        let mut new_cfg = self.cfg.clone();
        new_cfg.assignments.remove(index);
        let workspace = removed.workspace.as_deref().unwrap_or("General");
        self.persist_config(
            new_cfg,
            format!(
                "Asociación {} → {workspace} eliminada de AXWorkspace.",
                removed.skill
            ),
            crate::gui::ConfigRefresh::None,
        );
    }

    fn skill_row(&self, ui: &mut Ui, skill: &Skill, actions: &mut Vec<Action>) {
        let selected = self.selected_skill.as_deref() == Some(skill.name.as_str());
        let categories = skill_categories(&self.cfg, skill);
        let height = if self.cfg.preferences.density == crate::config::UiDensity::Compact {
            62.0
        } else {
            70.0
        };
        let width = ui.available_width().max(280.0);
        let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), Sense::click());
        if response.clicked() {
            actions.push(Action::SelectSkill(skill.name.clone()));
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
        let icon_rect = egui::Rect::from_min_size(
            egui::pos2(rect.min.x + 12.0, rect.center().y - 11.0),
            egui::vec2(22.0, 22.0),
        );
        paint(painter, icon_rect, Icon::Sparkles, theme::ACCENT_LIGHT);

        let title = if skill.dir_name == skill.name {
            skill.name.clone()
        } else {
            format!("{} · {}", skill.name, skill.dir_name)
        };
        widgets::paint_left_text(
            painter,
            rect.min.x + 44.0,
            rect.min.y + 20.0,
            &title,
            FontId::proportional(13.5),
            theme::TEXT,
            (rect.max.x - rect.min.x - 56.0).max(40.0),
        );
        let mut detail = skill
            .description
            .clone()
            .unwrap_or_else(|| "Sin descripción en frontmatter".to_owned());
        if categories.project {
            detail.push_str(" · en proyecto");
        } else if categories.general {
            detail.push_str(" · general");
        }
        if categories.infrastructure {
            detail.push_str(" · infraestructura");
        }
        if categories.pending {
            detail.push_str(" · pendiente de revisión");
        }
        widgets::paint_left_text(
            painter,
            rect.min.x + 44.0,
            rect.min.y + height - 18.0,
            &detail,
            FontId::proportional(11.5),
            theme::TEXT_MUTED,
            (rect.max.x - rect.min.x - 56.0).max(40.0),
        );
        ui.add_space(5.0);
    }

    pub(crate) fn render_skills(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        widgets::page_header(
            ui,
            "Skills",
            "Biblioteca real de skills con documentación, asociaciones y modo por proyecto.",
        );
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            let options: Vec<(SkillFilter, &str)> = SkillFilter::ALL
                .iter()
                .map(|filter| (*filter, filter.label()))
                .collect();
            if widgets::segmented(ui, &options, &mut self.skill_filter) {
                // La selección se conserva; el filtro se aplica al instante.
            }
            ui.label(
                RichText::new(format!("{} de {} skills", self.filtered_skill_names().len(), self.skills.len()))
                    .small()
                    .color(theme::TEXT_MUTED),
            );
        });
        ui.add_space(8.0);

        if let Some(error) = &self.core_error {
            ui.colored_label(theme::ERROR, error);
            ui.add_space(6.0);
        }
        if self.skills.is_empty() {
            if self.core_rx.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Cargando skills…");
                });
            } else {
                widgets::empty_state(
                    ui,
                    Icon::Sparkles,
                    "Sin skills válidas detectadas",
                    "Revisá skills_dir en Configuración: cada skill necesita un SKILL.md.",
                );
            }
            return;
        }

        let names = self.filtered_skill_names();
        let filtered: Vec<&Skill> = names
            .iter()
            .filter_map(|name| self.skills.iter().find(|skill| &skill.name == name))
            .collect();
        if filtered.is_empty() {
            widgets::empty_state(
                ui,
                Icon::Search,
                "Sin resultados para este filtro",
                "Probá con otra búsqueda o cambiá el filtro de categoría.",
            );
            if self.selected_skill.is_none() {
                return;
            }
        }
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                for skill in filtered {
                    self.skill_row(ui, skill, actions);
                }
            });
    }

    pub(crate) fn skill_detail(&mut self, ui: &mut Ui, skill: &Skill, actions: &mut Vec<Action>) {
        let owned = skill.clone();
        let categories = skill_categories(&self.cfg, &owned);
        let assignments: Vec<(usize, crate::config::Assignment)> = self
            .cfg
            .assignments
            .iter()
            .enumerate()
            .filter(|(_, assignment)| {
                owned.dir_name.eq_ignore_ascii_case(&assignment.skill)
                    || owned.name.eq_ignore_ascii_case(&assignment.skill)
            })
            .map(|(index, assignment)| (index, assignment.clone()))
            .collect();

        if self.skill_assign_workspace.trim().is_empty() {
            self.skill_assign_workspace = assignments
                .iter()
                .find_map(|(_, assignment)| assignment.workspace.clone())
                .or_else(|| self.workspaces.first().map(|ws| ws.name.clone()))
                .unwrap_or_else(|| "__general__".to_owned());
        }

        if self
            .skill_doc_cache
            .as_ref()
            .is_none_or(|cache| cache.path != owned.file)
        {
            let cache = match std::fs::read_to_string(&owned.file) {
                Ok(text) => SkillDocCache {
                    path: owned.file.clone(),
                    text,
                    error: None,
                },
                Err(error) => SkillDocCache {
                    path: owned.file.clone(),
                    text: String::new(),
                    error: Some(format!("No se pudo leer {}: {error}", owned.file.display())),
                },
            };
            self.skill_doc_cache = Some(cache);
        }
        let doc_text = self
            .skill_doc_cache
            .as_ref()
            .filter(|cache| cache.path == owned.file)
            .map(|cache| cache.text.clone());
        let doc_error = self
            .skill_doc_cache
            .as_ref()
            .filter(|cache| cache.path == owned.file)
            .and_then(|cache| cache.error.clone());

        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(40.0, 40.0), Sense::hover());
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(11), theme::accent_dim());
                    paint(ui.painter(), rect.shrink(10.0), Icon::Sparkles, theme::ACCENT_LIGHT);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&owned.name).strong().size(18.0).color(theme::TEXT));
                        ui.label(
                            RichText::new(format!("Carpeta: {}", owned.dir_name))
                                .small()
                                .color(theme::TEXT_MUTED),
                        );
                    });
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if categories.project {
                        widgets::badge(ui, "Proyecto", theme::ACCENT_LIGHT);
                    }
                    if categories.general {
                        widgets::badge(ui, "General", theme::TEXT_MUTED);
                    }
                    if categories.infrastructure {
                        widgets::badge(ui, "Infraestructura", theme::WARN);
                    }
                    if categories.pending {
                        widgets::badge(ui, "Pendiente de revisión", theme::WARN);
                    }
                });
                if let Some(description) = &owned.description {
                    ui.add_space(6.0);
                    ui.label(RichText::new(description).color(theme::TEXT_MUTED));
                }
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if widgets::action_button(
                        ui,
                        Some(Icon::File),
                        "Abrir SKILL.md",
                        ButtonKind::Secondary,
                        true,
                        0.0,
                        "Abre el archivo original sin modificarlo desde AXWorkspace",
                    )
                    .clicked()
                    {
                        actions.push(Action::OpenFile(owned.file.clone()));
                    }
                    if let Some(parent) = owned.file.parent() {
                        if widgets::action_button(
                            ui,
                            Some(Icon::Folder),
                            "Abrir carpeta",
                            ButtonKind::Ghost,
                            true,
                            0.0,
                            "Abre la carpeta de la skill",
                        )
                        .clicked()
                        {
                            actions.push(Action::OpenFolder(parent.to_path_buf()));
                        }
                    }
                });
                ui.add_space(10.0);
                ui.label(
                    RichText::new(owned.file.display().to_string())
                        .monospace()
                        .small()
                        .color(theme::TEXT_FAINT),
                );

                ui.add_space(12.0);
                widgets::section_header(
                    ui,
                    Icon::List,
                    "Asociaciones",
                    "Se guardan en la configuración de AXWorkspace; nunca editan SKILL.md",
                );
                widgets::show_card(ui, theme::SURFACE, false, |ui| {
                    if assignments.is_empty() {
                        ui.label(
                            RichText::new("Sin asociaciones configuradas.")
                                .color(theme::TEXT_MUTED),
                        );
                    } else {
                        for (index, assignment) in &assignments {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new(
                                            assignment
                                                .workspace
                                                .as_deref()
                                                .unwrap_or("General / infraestructura"),
                                        )
                                        .strong()
                                        .color(theme::TEXT),
                                    );
                                    let mut detail = assignment.mode.value().to_owned();
                                    if !assignment.role.is_empty() {
                                        detail.push_str(&format!(" · {}", assignment.role));
                                    }
                                    if assignment.infrastructure {
                                        detail.push_str(" · requiere autorización");
                                    }
                                    ui.label(
                                        RichText::new(detail)
                                            .small()
                                            .color(theme::TEXT_MUTED),
                                    );
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if widgets::icon_button(
                                        ui,
                                        Icon::Trash,
                                        "Quitar asociación",
                                        false,
                                        true,
                                    )
                                    .clicked()
                                    {
                                        actions.push(Action::RemoveAssignment(*index));
                                    }
                                });
                            });
                            ui.separator();
                        }
                    }

                    ui.add_space(8.0);
                    ui.label(RichText::new("Asignar o actualizar").strong().color(theme::TEXT));
                    let general_sentinel = "__general__";
                    if self.skill_assign_workspace.trim().is_empty() {
                        self.skill_assign_workspace = general_sentinel.to_owned();
                    }
                    let selected_workspace = if self.skill_assign_workspace == general_sentinel {
                        "General / sin workspace".to_owned()
                    } else {
                        self.skill_assign_workspace.clone()
                    };
                    egui::ComboBox::from_label("Workspace")
                        .selected_text(selected_workspace)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.skill_assign_workspace,
                                general_sentinel.to_owned(),
                                "General / sin workspace",
                            );
                            for workspace in &self.workspaces {
                                ui.selectable_value(
                                    &mut self.skill_assign_workspace,
                                    workspace.name.clone(),
                                    &workspace.name,
                                );
                            }
                        });
                    ui.add_space(4.0);
                    let mode_options = [
                        (SkillMode::Required, "Requerida"),
                        (SkillMode::OnDemand, "Bajo demanda"),
                        (SkillMode::Disabled, "Deshabilitada"),
                    ];
                    widgets::segmented(ui, &mode_options, &mut self.skill_assign_mode);
                    ui.horizontal(|ui| {
                        ui.label("Rol");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.skill_assign_role)
                                .hint_text("Rol dentro del proyecto (opcional)")
                                .desired_width(240.0),
                        );
                    });
                    ui.checkbox(
                        &mut self.skill_assign_infrastructure,
                        "Marcar como infraestructura (requiere autorización explícita)",
                    );
                    ui.add_space(6.0);
                    if widgets::action_button(
                        ui,
                        Some(Icon::Check),
                        "Guardar asociación",
                        ButtonKind::Primary,
                        true,
                        0.0,
                        "Guarda la asociación en config.toml de AXWorkspace",
                    )
                    .clicked()
                    {
                        let workspace = if self.skill_assign_workspace == general_sentinel {
                            None
                        } else {
                            Some(self.skill_assign_workspace.clone())
                        };
                        actions.push(Action::AssignSkill(SkillAssignmentRequest {
                            skill_dir: owned.dir_name.clone(),
                            skill_name: owned.name.clone(),
                            workspace,
                            mode: self.skill_assign_mode,
                            role: self.skill_assign_role.clone(),
                            infrastructure: self.skill_assign_infrastructure,
                        }));
                    }
                });

                ui.add_space(12.0);
                widgets::section_header(ui, Icon::File, "Documentación", "Contenido real de SKILL.md");
                widgets::show_card(ui, theme::SURFACE, false, |ui| {
                    if let Some(error) = doc_error {
                        ui.colored_label(theme::ERROR, error);
                    } else if let Some(text) = doc_text {
                        render_markdown(ui, &text);
                    } else {
                        ui.label(RichText::new("Cargando documentación…").color(theme::TEXT_MUTED));
                    }
                });
            });

        let _listed = skill_assignments(&self.cfg, &owned);
        let _color = Color32::TRANSPARENT;
    }
}
