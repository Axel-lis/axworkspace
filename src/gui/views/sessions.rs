//! Sesiones: historial real, inspección de manifiestos y reutilización de configuración.
use super::super::icons::{paint, Icon};
use super::super::theme;
use super::super::widgets::{self, ButtonKind};
use super::{parse_complexity, parse_profile};
use crate::gui::{runtime_label, Action, GuiApp, View};
use crate::runtime::{self, RuntimeKind};
use crate::session::{self, SessionRecord};
use eframe::egui::{self, Align2, CornerRadius, FontId, RichText, Sense, Stroke, Ui};

impl GuiApp {
    pub(crate) fn prepare_session_from_record(&mut self, record: SessionRecord) {
        let Some(ws) = self.workspaces.iter().find(|workspace| {
            workspace.name.eq_ignore_ascii_case(&record.workspace)
                || workspace
                    .alias
                    .as_deref()
                    .is_some_and(|alias| alias.eq_ignore_ascii_case(&record.workspace))
        }) else {
            self.set_status(
                format!(
                    "El workspace {} ya no está detectado; no se preparó la sesión.",
                    record.workspace
                ),
                true,
            );
            return;
        };
        let runtime = match runtime::resolve_runtime_name(&record.runtime) {
            Ok(kind) => kind,
            Err(error) => {
                self.set_status(format!("No se pudo reutilizar la sesión: {error:#}"), true);
                return;
            }
        };
        let (Some(complexity), Some(profile)) = (
            parse_complexity(&record.complexity),
            parse_profile(&record.profile),
        ) else {
            self.set_status(
                "La sesión registrada tiene complejidad o perfil no reconocidos; no se preparó.",
                true,
            );
            return;
        };
        self.selected_workspace = Some(ws.name.clone());
        self.launch_runtime = runtime;
        self.launch_complexity = complexity;
        self.launch_profile = profile;
        self.launch_task = record.task.clone().unwrap_or_default();
        self.launch_worktree = record.working_directory.clone();
        self.preview = None;
        self.view = View::Workspaces;
        self.search.clear();
        self.set_status(
            format!(
                "Configuración preparada desde la sesión de {} ({} · {} / {}). No se reanuda la conversación: revisá la tarea y lanzá cuando quieras.",
                ws.name, runtime_label(runtime), profile, complexity
            ),
            false,
        );
    }

    pub(crate) fn render_sessions(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        widgets::page_header(
            ui,
            "Sesiones",
            "Historial de lanzamientos reales. Reutilizar solo prepara la configuración; no reanuda conversaciones.",
        );
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if widgets::action_button(
                ui,
                Some(Icon::Refresh),
                "Actualizar historial",
                ButtonKind::Secondary,
                true,
                0.0,
                "Vuelve a leer sessions.jsonl desde state_dir",
            )
            .clicked()
            {
                actions.push(Action::RefreshSessions);
            }
            if self.sessions_rx.is_some() {
                ui.spinner();
                ui.label("Actualizando…");
            }
            ui.label(
                RichText::new(format!("{} sesiones registradas", self.sessions.len()))
                    .small()
                    .color(theme::TEXT_MUTED),
            );
        });
        ui.add_space(8.0);

        if let Some(error) = &self.sessions_error {
            ui.colored_label(theme::ERROR, error);
            ui.add_space(6.0);
        }

        if self.session_preview.is_some() {
            let (path, json) = {
                let preview = self.session_preview.as_ref().unwrap();
                (preview.path.clone(), preview.json.clone())
            };
            widgets::show_card(ui, theme::SURFACE, false, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Manifest de sesión").strong().color(theme::TEXT));
                        ui.label(
                            RichText::new(path.display().to_string())
                                .monospace()
                                .small()
                                .color(theme::TEXT_MUTED),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::action_button(
                            ui,
                            Some(Icon::Close),
                            "Cerrar",
                            ButtonKind::Ghost,
                            true,
                            0.0,
                            "Cerrar la vista del manifiesto",
                        )
                        .clicked()
                        {
                            self.session_preview = None;
                        }
                        if widgets::action_button(
                            ui,
                            Some(Icon::External),
                            "Abrir archivo",
                            ButtonKind::Secondary,
                            true,
                            0.0,
                            "Abre el JSON con la aplicación asociada",
                        )
                        .clicked()
                        {
                            actions.push(Action::OpenFile(path.clone()));
                        }
                    });
                });
                egui::ScrollArea::both()
                    .max_height(300.0)
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(&json)
                                    .monospace()
                                    .color(theme::TEXT_MUTED),
                            )
                            .wrap(),
                        );
                    });
            });
            ui.add_space(10.0);
        }

        if self.sessions.is_empty() {
            if self.sessions_rx.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Leyendo historial…");
                });
            } else {
                widgets::empty_state(
                    ui,
                    Icon::Clock,
                    "Todavía no hay sesiones registradas",
                    "Cuando launches una sesión desde Workspaces, va a aparecer acá con su manifiesto.",
                );
            }
            return;
        }

        let query = self.search.trim().to_lowercase();
        let filtered: Vec<&SessionRecord> = self
            .sessions
            .iter()
            .filter(|record| {
                query.is_empty()
                    || record.workspace.to_lowercase().contains(&query)
                    || record.runtime.to_lowercase().contains(&query)
                    || record.profile.to_lowercase().contains(&query)
                    || record.complexity.to_lowercase().contains(&query)
                    || record
                        .task
                        .as_deref()
                        .is_some_and(|task| task.to_lowercase().contains(&query))
            })
            .collect();
        if filtered.is_empty() {
            widgets::empty_state(
                ui,
                Icon::Search,
                "Sin sesiones para esta búsqueda",
                "Probá con otro término o limpiá el buscador con Ctrl+F.",
            );
            return;
        }

        let columns = [0.0_f32, 0.17, 0.34, 0.45, 0.56, 0.68, 0.82, 1.0];
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                let width = ui.available_width().max(720.0);
                let (header, _) =
                    ui.allocate_exact_size(egui::vec2(width, 30.0), Sense::hover());
                {
                    let painter = ui.painter();
                    painter.rect_filled(header, CornerRadius::same(8), theme::SURFACE_DEEP);
                    for (index, heading) in [
                        "Fecha",
                        "Proyecto",
                        "Runtime",
                        "Complejidad",
                        "Perfil",
                        "Resultado",
                        "Acciones",
                    ]
                    .iter()
                    .enumerate()
                    {
                        let content_width = header.width() - 20.0;
                        let x = header.min.x + 10.0 + content_width * columns[index];
                        let max_width =
                            (content_width * (columns[index + 1] - columns[index]) - 8.0).max(24.0);
                        widgets::paint_left_text(
                            painter,
                            x,
                            header.center().y,
                            heading,
                            FontId::proportional(11.5),
                            theme::TEXT_MUTED,
                            max_width,
                        );
                    }
                }
                ui.add_space(4.0);

                for (index, record) in filtered.iter().enumerate() {
                    let (rect, row_response) =
                        ui.allocate_exact_size(egui::vec2(width, 58.0), Sense::click());
                    let content_width = rect.width() - 20.0;
                    let col_x = |column: usize| rect.min.x + 10.0 + content_width * columns[column];
                    let col_w = |column: usize| {
                        (content_width * (columns[column + 1] - columns[column]) - 8.0).max(24.0)
                    };
                    let painter = ui.painter();
                    let fill = if index % 2 == 0 {
                        theme::SURFACE
                    } else {
                        theme::SURFACE_DEEP
                    };
                    painter.rect_filled(rect, CornerRadius::same(8), fill);
                    painter.rect_stroke(
                        rect,
                        CornerRadius::same(8),
                        Stroke::new(1.0, theme::BORDER_SOFT),
                        egui::StrokeKind::Inside,
                    );

                    widgets::paint_left_text(
                        painter,
                        col_x(0),
                        rect.center().y,
                        &session::format_timestamp(record.timestamp_ms),
                        FontId::proportional(12.0),
                        theme::TEXT_MUTED,
                        col_w(0),
                    );
                    let has_task = record
                        .task
                        .as_deref()
                        .is_some_and(|task| !task.trim().is_empty());
                    let project_y = if has_task {
                        rect.min.y + 20.0
                    } else {
                        rect.center().y
                    };
                    let project_label = match &record.working_directory {
                        Some(wd) if wd != &record.workspace_path => format!(
                            "{} · {}",
                            record.workspace,
                            wd.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "worktree".to_owned())
                        ),
                        _ => record.workspace.clone(),
                    };
                    widgets::paint_left_text(
                        painter,
                        col_x(1),
                        project_y,
                        &project_label,
                        FontId::proportional(13.0),
                        theme::TEXT,
                        col_w(1),
                    );
                    if let Some(task) = &record.task {
                        if has_task {
                            widgets::paint_left_text(
                                painter,
                                col_x(1),
                                rect.min.y + 40.0,
                                task.trim(),
                                FontId::proportional(11.0),
                                theme::TEXT_FAINT,
                                col_w(1),
                            );
                        }
                    }
                    widgets::paint_left_text(
                        painter,
                        col_x(2),
                        rect.center().y,
                        &runtime_display_name(&record.runtime),
                        FontId::proportional(12.5),
                        theme::TEXT,
                        col_w(2),
                    );
                    widgets::paint_left_text(
                        painter,
                        col_x(3),
                        rect.center().y,
                        &record.complexity,
                        FontId::proportional(12.5),
                        theme::TEXT_MUTED,
                        col_w(3),
                    );
                    widgets::paint_left_text(
                        painter,
                        col_x(4),
                        rect.center().y,
                        &record.profile,
                        FontId::proportional(12.5),
                        theme::TEXT_MUTED,
                        col_w(4),
                    );

                    let (badge_text, badge_color) = match record.pid {
                        Some(pid) => (format!("Lanzada · PID {pid}"), theme::SUCCESS),
                        None => ("Registrada".to_owned(), theme::TEXT_MUTED),
                    };
                    let badge_font = FontId::proportional(11.0);
                    let badge_text_width = painter
                        .layout_no_wrap(badge_text.clone(), badge_font.clone(), badge_color)
                        .size()
                        .x;
                    let badge_width = (badge_text_width + 16.0).min(col_w(5));
                    let badge_rect = egui::Rect::from_min_size(
                        egui::pos2(col_x(5), rect.center().y - 11.0),
                        egui::vec2(badge_width, 22.0),
                    );
                    painter.rect_filled(
                        badge_rect,
                        CornerRadius::same(11),
                        theme::tint(badge_color, 28),
                    );
                    painter.rect_stroke(
                        badge_rect,
                        CornerRadius::same(11),
                        Stroke::new(1.0, theme::tint(badge_color, 110)),
                        egui::StrokeKind::Inside,
                    );
                    painter.text(
                        badge_rect.center(),
                        Align2::CENTER_CENTER,
                        widgets::truncate(painter, &badge_text, badge_font.clone(), badge_width - 12.0),
                        badge_font,
                        badge_color,
                    );

                    let has_manifest = record.context_manifest.is_some();
                    let action_icons = [
                        (Icon::Eye, has_manifest, "Ver manifiesto de esta sesión"),
                        (
                            Icon::External,
                            has_manifest,
                            "Abrir manifiesto como archivo",
                        ),
                        (
                            Icon::History,
                            true,
                            "Preparar nueva sesión con esta configuración (no reanuda la conversación)",
                        ),
                    ];
                    let actions_width = 32.0 * 3.0 + 6.0 * 2.0;
                    let mut next_x = rect.max.x - 10.0 - actions_width;
                    let mut action_clicked = false;
                    for (action_index, (icon, enabled, tooltip)) in
                        action_icons.iter().enumerate()
                    {
                        let button_rect = egui::Rect::from_min_size(
                            egui::pos2(next_x, rect.center().y - 16.0),
                            egui::vec2(32.0, 32.0),
                        );
                        let sense = if *enabled {
                            Sense::click()
                        } else {
                            Sense::hover()
                        };
                        let response = ui.interact(
                            button_rect,
                            egui::Id::unique((
                                "ax_session_action",
                                record.timestamp_ms,
                                action_index,
                            )),
                            sense,
                        );
                        if response.hovered() {
                            painter.rect_filled(
                                button_rect,
                                CornerRadius::same(8),
                                theme::SURFACE_RAISED,
                            );
                        }
                        paint(
                            painter,
                            button_rect.shrink(7.0),
                            *icon,
                            if *enabled {
                                theme::TEXT_MUTED
                            } else {
                                theme::TEXT_FAINT
                            },
                        );
                        let clicked = response.clicked();
                        if clicked {
                            action_clicked = true;
                        }
                        if response.hovered() {
                            let _ = response.on_hover_text(*tooltip);
                        }
                        if clicked {
                            match action_index {
                                0 => {
                                    if let Some(path) = &record.context_manifest {
                                        actions.push(Action::OpenManifest(path.clone()));
                                    }
                                }
                                1 => {
                                    if let Some(path) = &record.context_manifest {
                                        actions.push(Action::OpenFile(path.clone()));
                                    }
                                }
                                _ => actions.push(Action::ReuseSession((*record).clone())),
                            }
                        }
                        next_x += 38.0;
                    }
                    // Toda la fila es superficie seleccionable: click (fuera de los iconos)
                    // prepara una sesión nueva con esta configuración.
                    if row_response.clicked() && !action_clicked {
                        actions.push(Action::ReuseSession((*record).clone()));
                    }
                    if row_response.hovered() && !action_clicked {
                        let _ = row_response.on_hover_text(
                            "Preparar nueva sesión con esta configuración (no reanuda la conversación)",
                        );
                    }
                    ui.add_space(4.0);
                }
            });
    }
}

fn runtime_display_name(value: &str) -> String {
    match runtime::resolve_runtime_name(value) {
        Ok(RuntimeKind::Opencode) => "OpenCode".to_owned(),
        Ok(RuntimeKind::Codex) => "Codex".to_owned(),
        Ok(RuntimeKind::Hermes) => "Hermes".to_owned(),
        Err(_) => value.to_owned(),
    }
}
