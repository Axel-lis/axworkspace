//! Runtimes: detección real, capacidades implementadas y runtime predeterminado.
use super::super::icons::{paint, paint_filled, Icon};
use super::super::theme;
use super::super::widgets::{self, ButtonKind};
use crate::gui::{runtime_label, Action, GuiApp};
use crate::runtime::{RuntimeInfo, RuntimeKind};
use eframe::egui::{self, RichText, Sense, Ui};

pub(crate) struct RuntimeCapability {
    label: &'static str,
    implemented: bool,
}

fn integration_label(kind: RuntimeKind) -> (&'static str, egui::Color32) {
    match kind {
        RuntimeKind::Opencode => ("Integración completa", theme::SUCCESS),
        RuntimeKind::Codex => ("Integración parcial", theme::WARN),
        RuntimeKind::Hermes => ("Integración parcial", theme::WARN),
    }
}

fn capabilities(kind: RuntimeKind, info: &RuntimeInfo) -> Vec<RuntimeCapability> {
    let detected = info.available;
    let mut out = vec![
        RuntimeCapability {
            label: "Detección de ejecutable",
            implemented: detected,
        },
        RuntimeCapability {
            label: "Versión",
            implemented: info.version.is_some(),
        },
        RuntimeCapability {
            label: "Lanzamiento con manifiesto WSX",
            implemented: detected,
        },
    ];
    match kind {
        RuntimeKind::Opencode => out.push(RuntimeCapability {
            label: "Sondeo MCP (opencode mcp list)",
            implemented: detected,
        }),
        RuntimeKind::Codex => out.push(RuntimeCapability {
            label: "Sondeo MCP no integrado",
            implemented: false,
        }),
        RuntimeKind::Hermes => out.push(RuntimeCapability {
            label: "Sondeo MCP no integrado",
            implemented: false,
        }),
    }
    out
}

impl GuiApp {
    pub(crate) fn render_runtimes(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        widgets::page_header(
            ui,
            "Runtimes",
            "Agentes locales detectados, sin afirmar compatibilidades no verificadas.",
        );
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if widgets::action_button(
                ui,
                Some(Icon::Refresh),
                "Detectar runtimes",
                ButtonKind::Secondary,
                true,
                0.0,
                "Busca los ejecutables en PATH y consulta su versión",
            )
            .clicked()
            {
                actions.push(Action::RefreshRuntimes);
            }
            if self.runtimes_rx.is_some() {
                ui.spinner();
                ui.label("Detectando…");
            }
        });
        ui.add_space(8.0);

        if self.runtimes.is_empty() {
            if self.runtimes_rx.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Detectando runtimes en PATH…");
                });
            } else {
                widgets::empty_state(
                    ui,
                    Icon::Cpu,
                    "Sin datos de runtimes",
                    "Tocá «Detectar runtimes» para actualizar la detección.",
                );
            }
            return;
        }

        let default_kind = self.cfg.effective_runtime();
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                for info in &self.runtimes {
                    let is_default = info.runtime == default_kind;
                    let (integration, integration_color) = integration_label(info.runtime);
                    widgets::show_card(ui, theme::SURFACE, is_default, |ui| {
                        ui.horizontal(|ui| {
                            let (rect, _) =
                                ui.allocate_exact_size(egui::vec2(42.0, 42.0), Sense::hover());
                            ui.painter().rect_filled(
                                rect,
                                egui::CornerRadius::same(11),
                                if info.available {
                                    theme::accent_dim()
                                } else {
                                    theme::SURFACE_RAISED
                                },
                            );
                            paint(
                                ui.painter(),
                                rect.shrink(10.0),
                                Icon::Cpu,
                                if info.available {
                                    theme::ACCENT_LIGHT
                                } else {
                                    theme::TEXT_FAINT
                                },
                            );
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(runtime_label(info.runtime))
                                        .strong()
                                        .size(16.0)
                                        .color(theme::TEXT),
                                );
                                ui.label(
                                    RichText::new(format!("Prioridad {}", info.priority))
                                        .small()
                                        .color(theme::TEXT_MUTED),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if is_default {
                                    widgets::badge(ui, "Predeterminado", theme::ACCENT_LIGHT);
                                }
                                widgets::badge(
                                    ui,
                                    if info.available {
                                        "Disponible"
                                    } else {
                                        "No disponible"
                                    },
                                    if info.available {
                                        theme::SUCCESS
                                    } else {
                                        theme::ERROR
                                    },
                                );
                                widgets::badge(ui, integration, integration_color);
                            });
                        });

                        ui.add_space(6.0);
                        egui::Grid::new(("ax_runtime_meta", runtime_label(info.runtime)))
                            .num_columns(2)
                            .spacing([16.0, 4.0])
                            .show(ui, |ui| {
                                ui.label(RichText::new("Versión").small().strong().color(theme::TEXT_MUTED));
                                ui.label(
                                    RichText::new(info.version.as_deref().unwrap_or("—"))
                                        .color(theme::TEXT),
                                );
                                ui.end_row();
                                ui.label(RichText::new("Ejecutable").small().strong().color(theme::TEXT_MUTED));
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(
                                            info.executable
                                                .as_deref()
                                                .map(|path| path.display().to_string())
                                                .unwrap_or_else(|| "— (no está en PATH)".to_owned()),
                                        )
                                        .monospace()
                                        .small()
                                        .color(theme::TEXT_MUTED),
                                    )
                                    .wrap(),
                                );
                                ui.end_row();
                            });

                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("Capacidades efectivamente implementadas")
                                .small()
                                .strong()
                                .color(theme::TEXT_MUTED),
                        );
                        ui.horizontal_wrapped(|ui| {
                            for capability in capabilities(info.runtime, info) {
                                let color = if capability.implemented {
                                    theme::SUCCESS
                                } else {
                                    theme::TEXT_FAINT
                                };
                                let icon = if capability.implemented {
                                    Icon::Check
                                } else {
                                    Icon::Close
                                };
                                let (rect, _) =
                                    ui.allocate_exact_size(egui::vec2(16.0, 16.0), Sense::hover());
                                paint(ui.painter(), rect, icon, color);
                                ui.label(
                                    RichText::new(capability.label)
                                        .small()
                                        .color(if capability.implemented {
                                            theme::TEXT
                                        } else {
                                            theme::TEXT_FAINT
                                        }),
                                );
                            }
                        });

                        ui.add_space(8.0);
                        if widgets::action_button(
                            ui,
                            Some(Icon::Check),
                            if is_default {
                                "Runtime predeterminado"
                            } else {
                                "Usar como predeterminado"
                            },
                            if is_default {
                                ButtonKind::Ghost
                            } else {
                                ButtonKind::Secondary
                            },
                            info.available && !is_default,
                            0.0,
                            if info.available {
                                "Guarda este runtime como predeterminado en AXWorkspace"
                            } else {
                                "Runtime no detectado en PATH"
                            },
                        )
                        .clicked()
                        {
                            actions.push(Action::SetDefaultRuntime(info.runtime));
                        }
                        let _ = paint_filled;
                    });
                    ui.add_space(8.0);
                }
            });
    }
}
