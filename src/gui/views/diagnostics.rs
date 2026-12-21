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

fn render_memory_doctor_card(ui: &mut Ui, report: Option<&crate::memory::MemoryDoctor>, loading: bool, error: Option<&str>, actions: &mut Vec<Action>) {
        widgets::show_card(ui, theme::SURFACE, false, |ui| {
            ui.horizontal(|ui| {
                widgets::section_header(ui, Icon::Clock, "Memoria de proyectos", "Identidad y cobertura de la fuente Engram configurada; solo metadatos.");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::action_button(ui, Some(Icon::Refresh), "Actualizar memoria", ButtonKind::Ghost, !loading, 0.0, "Consulta SQLite en background; no lee cuerpos ni títulos").clicked() {
                        actions.push(Action::RefreshMemoryDoctor);
                    }
                });
            });
            if loading {
                ui.horizontal(|ui| { ui.spinner(); ui.label("Leyendo metadatos de memoria en segundo plano…"); });
            } else if let Some(error) = &error {
                ui.colored_label(theme::ERROR, format!("No se pudo completar el diagnóstico: {error}"));
            } else if let Some(report) = report {
                if report.provider_status != crate::memory::State::Ready {
                    ui.colored_label(theme::WARN, format!("Proveedor: {:?}; la cobertura no se pudo verificar.", report.provider_status));
                } else {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(format!("{} identidades Engram", report.engram_identity_count));
                        ui.separator(); ui.label(format!("{} workspaces vinculados", report.linked_workspace_count));
                        ui.separator(); ui.label(format!("{} con summaries", report.workspaces_with_summaries));
                        ui.separator(); ui.label(format!("{} sin summaries", report.workspaces_without_summaries));
                        ui.separator(); ui.label(format!("{} identidades temporales (heurística)", report.temporary_identity_count));
                        ui.separator(); ui.label(format!("{} identidades Engram sin vínculo", report.unassociated_engram_projects.len()));
                        ui.separator(); ui.label(format!("{} discrepancias sesión/proyecto", report.session_project_mismatches));
                        ui.separator(); ui.label(format!("{} candidatos a fragmentación", report.possible_fragmentation_count));
                    });
                    ui.label(RichText::new("Un candidato no demuestra una colisión. No se fusionan identidades ni se reasignan observaciones.").small().color(theme::TEXT_MUTED));
                    for finding in &report.workspaces {
                        if finding.status != "Healthy" || finding.shared_mapping_workspaces > 1 {
                            egui::CollapsingHeader::new(format!("{} · {}", finding.workspace, finding.status))
                                .id_salt(("memory_workspace_finding", &finding.workspace))
                                .show(ui, |ui| {
                                    ui.label(format!("Mapping: {}", finding.mapping.as_deref().unwrap_or("sin vincular")));
                                    ui.label(format!("Summaries visibles: {}", finding.summary_count.map(|n|n.to_string()).unwrap_or_else(||"no verificable".into())));
                                    if finding.shared_mapping_workspaces > 1 { ui.label(format!("{} workspaces comparten esta clave; requiere decisión humana.", finding.shared_mapping_workspaces)); }
                                });
                        }
                    }
                    for identity in &report.identities {
                        if identity.temporary_heuristic || identity.distinct_directories > 1 {
                            egui::CollapsingHeader::new(format!("Identidad {} · {} directorios", identity.project, identity.distinct_directories))
                                .id_salt(("memory_identity_finding", &identity.project))
                                .show(ui, |ui| {
                                    ui.label(format!("Sesiones: {} · observaciones visibles: {} · summaries: {} · sesiones sin summary: {}", identity.sessions, identity.observations, identity.summaries, identity.sessions_without_summary));
                                    if identity.temporary_heuristic { ui.label("La clave parece temporal; es heurística y no implica que sea descartable."); }
                                    if identity.distinct_directories > 1 { ui.label("Múltiples directorios históricos bajo una identidad. Sin asociación demostrada a worktrees actuales."); }
                                });
                        }
                    }
                    for mismatch in &report.mismatch_details {
                        egui::CollapsingHeader::new(format!("Discrepancia: {} → {}", mismatch.session_project, mismatch.observation_project))
                            .id_salt(("memory_project_mismatch", &mismatch.session_project, &mismatch.observation_project, &mismatch.observation_type))
                            .show(ui, |ui| {
                                ui.label(format!("Tipo: {} · directorio: {}", mismatch.observation_type, mismatch.directory_relation));
                                ui.label(format!("Posible explicación: {}", mismatch.possible_explanation));
                                ui.label(format!("Confianza: {}. No se inspeccionó contenido ni se cambió la asociación.", mismatch.confidence));
                            });
                    }
                }
            } else {
                ui.label("La consulta se inicia al abrir esta vista; no afecta el inicio normal de AXWorkspace.");
            }
        });
        ui.add_space(8.0);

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

        render_memory_doctor_card(ui, self.memory_doctor.as_ref(), self.memory_doctor_rx.is_some(), self.memory_doctor_error.as_deref(), actions);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::{MemoryDoctor, MemoryMismatch, MemoryWorkspaceFinding, State};

    #[test]
    fn memory_doctor_panel_renders_metadata_and_mismatch_without_app_startup() {
        let report = MemoryDoctor {
            schema_version: 1,
            provider_status: State::Ready,
            workspace_count: 1,
            linked_workspace_count: 1,
            workspaces_with_summaries: 0,
            workspaces_without_summaries: 1,
            workspaces: vec![MemoryWorkspaceFinding {
                workspace: "demo".into(),
                mapping: Some("demo-memory".into()),
                status: "NoVisibleSummaries".into(),
                summary_count: Some(0),
                shared_mapping_workspaces: 1,
            }],
            engram_identity_count: 2,
            identities: vec![],
            unassociated_engram_projects: vec![],
            temporary_identity_count: 0,
            possible_fragmentation_count: 0,
            session_project_mismatches: 1,
            mismatch_details: vec![MemoryMismatch {
                session_project: "demo".into(),
                observation_project: "other".into(),
                observation_type: "decision".into(),
                directory_relation: "No current workspace/worktree match demonstrated".into(),
                possible_explanation: "Cross-repository work or mistaken assignment".into(),
                confidence: "low",
            }],
            limitations: vec![],
        };
        let ctx = egui::Context::default();
        let mut actions = Vec::new();
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0))),
            ..Default::default()
        };
        let mut output = ctx.run_ui(raw, |ui| {
            render_memory_doctor_card(ui, Some(&report), false, None, &mut actions);
        });
        assert!(!output.shapes.is_empty());
        assert!(actions.is_empty());
        output.textures_delta.clear();
    }
}
