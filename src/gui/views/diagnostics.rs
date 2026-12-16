//! Diagnóstico visual agrupado, con salida técnica completa opcional.
use super::super::icons::{paint, Icon};
use super::super::theme;
use super::super::widgets::{self, ButtonKind};
use crate::gui::{runtime_label, Action, GuiApp};
use crate::mcp::McpStatus;
use crate::registry::{DiagnosticCheck, DiagnosticGroup};
use eframe::egui::{self, RichText, Sense, Ui};

fn group_icon(group: DiagnosticGroup) -> Icon {
    match group {
        DiagnosticGroup::Environment => Icon::Server,
        DiagnosticGroup::Tools => Icon::Terminal,
        DiagnosticGroup::Configuration => Icon::Sliders,
        DiagnosticGroup::Repositories => Icon::Branch,
        DiagnosticGroup::Skills => Icon::Sparkles,
        DiagnosticGroup::Mcps => Icon::Plug,
        DiagnosticGroup::Runtimes => Icon::Cpu,
    }
}

fn check_row(ui: &mut Ui, check: &DiagnosticCheck) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), Sense::hover());
        paint(
            ui.painter(),
            rect,
            if check.ok { Icon::Check } else { Icon::Alert },
            if check.ok { theme::SUCCESS } else { theme::ERROR },
        );
        ui.label(RichText::new(&check.key).strong().color(theme::TEXT));
        ui.add(
            egui::Label::new(RichText::new(&check.detail).color(theme::TEXT_MUTED)).wrap(),
        );
    });
}

impl GuiApp {
    pub(crate) fn render_doctor(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        widgets::page_header(
            ui,
            "Diagnóstico",
            "Estado verificable del entorno, agrupado para lectura rápida y sin secretos.",
        );
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if widgets::action_button(
                ui,
                Some(Icon::Refresh),
                "Ejecutar diagnóstico",
                ButtonKind::Secondary,
                true,
                0.0,
                "Recalcula rutas, herramientas y conteos sin leer credenciales",
            )
            .clicked()
            {
                actions.push(Action::RefreshDoctor);
            }
            let raw_ready = self.doctor.is_some();
            if widgets::action_button(
                ui,
                Some(if self.show_doctor_raw {
                    Icon::ChevronDown
                } else {
                    Icon::Eye
                }),
                if self.show_doctor_raw {
                    "Ocultar salida técnica"
                } else {
                    "Ver salida técnica"
                },
                ButtonKind::Ghost,
                raw_ready,
                0.0,
                "Muestra el mismo texto que `wsx doctor`",
            )
            .clicked()
            {
                self.show_doctor_raw = !self.show_doctor_raw;
            }
            if self.doctor_rx.is_some() {
                ui.spinner();
                ui.label("Ejecutando…");
            }
        });
        ui.add_space(8.0);

        if let Some(error) = &self.doctor_error {
            ui.colored_label(theme::ERROR, error);
            ui.add_space(6.0);
        }
        let Some(report) = &self.doctor else {
            if self.doctor_rx.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Recolectando diagnóstico…");
                });
            } else {
                widgets::empty_state(
                    ui,
                    Icon::Activity,
                    "Sin diagnóstico disponible",
                    "Tocá «Ejecutar diagnóstico» para generarlo.",
                );
            }
            return;
        };

        let mut sections: Vec<(DiagnosticGroup, Vec<DiagnosticCheck>)> = Vec::new();
        for group in DiagnosticGroup::ALL {
            let mut checks: Vec<DiagnosticCheck> = report
                .checks
                .iter()
                .filter(|check| check.group == group)
                .cloned()
                .collect();
            match group {
                DiagnosticGroup::Repositories => {
                    let dirty = self.workspaces.iter().filter(|ws| ws.dirty).count();
                    let clean = self.workspaces.len().saturating_sub(dirty);
                    checks.push(DiagnosticCheck {
                        group,
                        key: "workspaces".to_owned(),
                        ok: report.workspaces > 0,
                        detail: format!(
                            "{} detectados · {} con cambios · {} limpios",
                            report.workspaces, dirty, clean
                        ),
                    });
                }
                DiagnosticGroup::Skills => {
                    checks.push(DiagnosticCheck {
                        group,
                        key: "skills".to_owned(),
                        ok: report.skills > 0,
                        detail: format!(
                            "{} detectadas · {} pendientes de revisión",
                            report.skills,
                            self.cfg.pending_skill_review.len()
                        ),
                    });
                }
                DiagnosticGroup::Mcps => {
                    if self.mcps.is_empty() {
                        checks.push(DiagnosticCheck {
                            group,
                            key: "estado".to_owned(),
                            ok: self.mcp_rx.is_some(),
                            detail: if self.mcp_rx.is_some() {
                                "Verificando MCPs…".to_owned()
                            } else {
                                "Sin MCPs cargados; tocá Probar MCPs en la pantalla MCPs".to_owned()
                            },
                        });
                    } else {
                        for info in &self.mcps {
                            checks.push(DiagnosticCheck {
                                group,
                                key: info.name.clone(),
                                ok: info.status == McpStatus::Connected,
                                detail: format!(
                                    "{} · política {} · {}",
                                    info.status,
                                    info.policy,
                                    info.transport
                                ),
                            });
                        }
                    }
                }
                DiagnosticGroup::Runtimes => {
                    if self.runtimes.is_empty() {
                        checks.push(DiagnosticCheck {
                            group,
                            key: "estado".to_owned(),
                            ok: self.runtimes_rx.is_some(),
                            detail: if self.runtimes_rx.is_some() {
                                "Detectando runtimes…".to_owned()
                            } else {
                                "Detectá runtimes desde la pantalla Runtimes".to_owned()
                            },
                        });
                    } else {
                        for info in &self.runtimes {
                            checks.push(DiagnosticCheck {
                                group,
                                key: runtime_label(info.runtime).to_owned(),
                                ok: info.available,
                                detail: match (&info.version, &info.executable) {
                                    (Some(version), Some(path)) => {
                                        format!("{version} · {}", path.display())
                                    }
                                    (Some(version), None) => version.clone(),
                                    (None, Some(path)) => path.display().to_string(),
                                    (None, None) => "no está en PATH".to_owned(),
                                },
                            });
                        }
                    }
                }
                _ => {}
            }
            if !checks.is_empty() {
                sections.push((group, checks));
            }
        }

        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                for (group, checks) in &sections {
                    let ok_count = checks.iter().filter(|check| check.ok).count();
                    let all_ok = ok_count == checks.len();
                    widgets::show_card(ui, theme::SURFACE, false, |ui| {
                        ui.horizontal(|ui| {
                            let (rect, _) =
                                ui.allocate_exact_size(egui::vec2(20.0, 20.0), Sense::hover());
                            paint(ui.painter(), rect.shrink(2.0), group_icon(*group), theme::TEXT_MUTED);
                            ui.label(
                                RichText::new(format!(
                                    "{} — {ok_count}/{} ok",
                                    group.title(),
                                    checks.len()
                                ))
                                .strong()
                                .color(if all_ok { theme::TEXT } else { theme::WARN }),
                            );
                        });
                        egui::CollapsingHeader::new(
                            RichText::new(format!("{} verificaciones", checks.len()))
                                .small()
                                .color(theme::TEXT_FAINT),
                        )
                        .id_salt(("ax_doctor_group", group.title()))
                        .default_open(checks.iter().any(|check| !check.ok))
                        .show(ui, |ui| {
                            for check in checks {
                                check_row(ui, check);
                                ui.add_space(2.0);
                            }
                        });
                    });
                    ui.add_space(8.0);
                }

                if self.show_doctor_raw {
                    widgets::show_card(ui, theme::SURFACE, false, |ui| {
                        ui.horizontal(|ui| {
                            widgets::section_header(
                                ui,
                                Icon::File,
                                "Salida técnica completa",
                                "Igual que `wsx doctor`",
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if widgets::action_button(
                                    ui,
                                    Some(Icon::Copy),
                                    "Copiar salida",
                                    ButtonKind::Secondary,
                                    true,
                                    0.0,
                                    "Copia el texto completo al portapapeles",
                                )
                                .clicked()
                                {
                                    actions.push(Action::CopyText(report.raw.clone()));
                                }
                            });
                        });
                        egui::ScrollArea::both()
                            .max_height(340.0)
                            .auto_shrink(false)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&report.raw)
                                            .monospace()
                                            .color(theme::TEXT_MUTED),
                                    )
                                    .wrap(),
                                );
                            });
                    });
                }
            });
    }
}
