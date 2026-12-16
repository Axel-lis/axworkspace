//! Registro MCP: estado verificado, distinciones clave y políticas propias de AXWorkspace.
use super::super::icons::{paint, Icon};
use super::super::theme;
use super::super::widgets::{self, ButtonKind};
use super::mcp_policy_label;
use crate::config::McpPolicy;
use crate::gui::{Action, GuiApp};
use crate::mcp::{McpInfo, McpStatus};
use crate::session;
use eframe::egui::{self, RichText, Sense, Stroke, Ui};

fn status_label(status: McpStatus) -> &'static str {
    match status {
        McpStatus::Connected => "Conectado",
        McpStatus::Error => "Error",
        McpStatus::Unverified => "Sin verificar",
        McpStatus::Disabled => "Deshabilitado",
    }
}

fn status_color(status: McpStatus) -> egui::Color32 {
    match status {
        McpStatus::Connected => theme::SUCCESS,
        McpStatus::Error => theme::ERROR,
        McpStatus::Unverified => theme::WARN,
        McpStatus::Disabled => theme::TEXT_MUTED,
    }
}

fn availability_label(info: &McpInfo) -> (&'static str, egui::Color32) {
    if info.configured {
        ("Disponible en OpenCode", theme::SUCCESS)
    } else {
        ("Solo política local", theme::TEXT_MUTED)
    }
}

fn connection_label(info: &McpInfo) -> (&'static str, egui::Color32) {
    match info.status {
        McpStatus::Connected => ("Conexión efectiva", theme::SUCCESS),
        McpStatus::Error => ("Sin conexión efectiva", theme::ERROR),
        McpStatus::Unverified => ("Conexión sin verificar", theme::WARN),
        McpStatus::Disabled => ("Deshabilitado por política", theme::TEXT_MUTED),
    }
}

fn session_label(info: &McpInfo) -> (&'static str, egui::Color32) {
    match info.policy {
        McpPolicy::Base => ("Base en sesiones", theme::SUCCESS),
        McpPolicy::OnDemand => ("Bajo demanda en sesiones", theme::TEXT_MUTED),
        McpPolicy::Disabled => ("Excluido de sesiones", theme::ERROR),
    }
}

impl GuiApp {
    pub(crate) fn render_mcps(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        widgets::page_header(
            ui,
            "MCPs",
            "Estado real contra OpenCode y políticas propias de AXWorkspace para nuevas sesiones.",
        );
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if widgets::action_button(
                ui,
                Some(Icon::Refresh),
                "Probar MCPs",
                ButtonKind::Secondary,
                true,
                0.0,
                "Consulta opencode mcp list sin modificar configuraciones globales",
            )
            .clicked()
            {
                actions.push(Action::RefreshMcp);
            }
            if self.mcp_rx.is_some() {
                ui.spinner();
                ui.label("Probando contra el runtime…");
            }
            if let Some(ms) = self.mcp_verified_at {
                ui.label(
                    RichText::new(format!("Última verificación: {}", session::format_timestamp(ms)))
                        .small()
                        .color(theme::TEXT_FAINT),
                );
            }
        });
        ui.add_space(6.0);
        if let Some(error) = &self.mcp_error {
            ui.colored_label(theme::ERROR, error);
            ui.add_space(6.0);
        }
        if self.mcps.is_empty() {
            if self.mcp_rx.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Consultando configuración y estado de MCPs…");
                });
            } else {
                widgets::empty_state(
                    ui,
                    Icon::Plug,
                    "Sin MCPs detectados",
                    "Configurá servidores en opencode.json o políticas en Configuración.",
                );
            }
            return;
        }

        let query = self.search.trim().to_lowercase();
        let filtered: Vec<&McpInfo> = self
            .mcps
            .iter()
            .filter(|info| query.is_empty() || info.name.to_lowercase().contains(&query))
            .collect();
        ui.label(
            RichText::new(format!("{} de {} MCPs", filtered.len(), self.mcps.len()))
                .small()
                .color(theme::TEXT_MUTED),
        );
        ui.add_space(6.0);

        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                for info in filtered {
                    let is_error = info.status == McpStatus::Error;
                    widgets::show_card(ui, theme::SURFACE, is_error, |ui| {
                        ui.horizontal(|ui| {
                            let (rect, _) =
                                ui.allocate_exact_size(egui::vec2(36.0, 36.0), Sense::hover());
                            ui.painter().rect_filled(
                                rect,
                                egui::CornerRadius::same(10),
                                theme::tint(status_color(info.status), 30),
                            );
                            paint(
                                ui.painter(),
                                rect.shrink(9.0),
                                Icon::Plug,
                                status_color(info.status),
                            );
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(&info.name)
                                        .strong()
                                        .size(15.0)
                                        .color(theme::TEXT),
                                );
                                ui.label(
                                    RichText::new(super::mcp_description(&info.name))
                                        .color(theme::TEXT_MUTED),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                widgets::badge(ui, status_label(info.status), status_color(info.status));
                                widgets::badge(
                                    ui,
                                    mcp_policy_label(info.policy),
                                    match info.policy {
                                        McpPolicy::Base => theme::SUCCESS,
                                        McpPolicy::OnDemand => theme::TEXT_MUTED,
                                        McpPolicy::Disabled => theme::ERROR,
                                    },
                                );
                            });
                        });

                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            let (label, color) = availability_label(info);
                            widgets::badge(ui, label, color);
                            let (label, color) = connection_label(info);
                            widgets::badge(ui, label, color);
                            let (label, color) = session_label(info);
                            widgets::badge(ui, label, color);
                        });

                        ui.add_space(6.0);
                        egui::Grid::new(("ax_mcp_meta", info.name.clone()))
                            .num_columns(2)
                            .spacing([14.0, 4.0])
                            .show(ui, |ui| {
                                ui.label(RichText::new("Transporte").small().strong().color(theme::TEXT_MUTED));
                                ui.label(RichText::new(&info.transport).color(theme::TEXT));
                                ui.end_row();
                                ui.label(RichText::new("Runtime asociado").small().strong().color(theme::TEXT_MUTED));
                                ui.label(RichText::new(if info.configured { "OpenCode" } else { "—" }).color(theme::TEXT));
                                ui.end_row();
                                ui.label(RichText::new("Configurado en OpenCode").small().strong().color(theme::TEXT_MUTED));
                                ui.label(
                                    RichText::new(if info.configured { "Sí" } else { "No" })
                                        .color(if info.configured { theme::SUCCESS } else { theme::TEXT_MUTED }),
                                );
                                ui.end_row();
                                ui.label(RichText::new("Habilitado para sesión").small().strong().color(theme::TEXT_MUTED));
                                ui.label(
                                    RichText::new(if info.effective_enabled { "Sí" } else { "No" })
                                        .color(if info.effective_enabled {
                                            theme::SUCCESS
                                        } else {
                                            theme::TEXT_MUTED
                                        }),
                                );
                                ui.end_row();
                                if let Some(ms) = self.mcp_verified_at {
                                    ui.label(
                                        RichText::new("Última verificación")
                                            .small()
                                            .strong()
                                            .color(theme::TEXT_MUTED),
                                    );
                                    ui.label(
                                        RichText::new(session::format_timestamp(ms))
                                            .small()
                                            .color(theme::TEXT_MUTED),
                                    );
                                    ui.end_row();
                                }
                                ui.label(RichText::new("Detalle").small().strong().color(theme::TEXT_MUTED));
                                ui.label(
                                    RichText::new(&info.detail)
                                        .color(if is_error { theme::ERROR } else { theme::TEXT_MUTED }),
                                );
                                ui.end_row();
                            });

                        if is_error {
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("Revisá que el servidor MCP esté disponible y que su configuración en OpenCode sea correcta. AXWorkspace no modifica opencode.json.")
                                    .small()
                                    .color(theme::WARN),
                            );
                        }

                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("Política para nuevas sesiones")
                                .small()
                                .strong()
                                .color(theme::TEXT_MUTED),
                        );
                        let mut policy = info.policy;
                        let options = [
                            (McpPolicy::Base, "Base"),
                            (McpPolicy::OnDemand, "Bajo demanda"),
                            (McpPolicy::Disabled, "Deshabilitada"),
                        ];
                        if widgets::segmented(ui, &options, &mut policy) && policy != info.policy {
                            actions.push(Action::SaveMcpPolicy {
                                name: info.name.clone(),
                                policy,
                            });
                        }
                        ui.label(
                            RichText::new(format!("Origen: {} · AXWorkspace solo guarda esta política en su config.toml.", info.source))
                                .small()
                                .color(theme::TEXT_FAINT),
                        );
                    });
                    ui.add_space(8.0);

                    let _ = Stroke::NONE;
                }
            });
    }
}
