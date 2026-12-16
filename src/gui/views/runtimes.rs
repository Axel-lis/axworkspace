//! Runtimes: detección real y verificación por capacidad, sin afirmar integraciones.
//!
//! Niveles que distingue la GUI (de menor a mayor evidencia):
//! - `Detectada`: el runtime/artefacto existe en el entorno.
//! - `Preparada`: AXWorkspace generó el contexto (manifiesto/config) para la sesión.
//! - `Reconocida`: el runtime recibió ese contexto (p. ej. prompt inicial).
//! - `Verificada`: hay evidencia directa (cwd al lanzar, probe del runtime).
//! - `Pendiente`: todavía no hay mecanismo o evidencia; nunca se muestra como completa.
use super::super::icons::{paint, Icon};
use super::super::theme;
use super::super::widgets::{self, ButtonKind};
use crate::gui::{runtime_label, Action, GuiApp};
use crate::runtime::{RuntimeInfo, RuntimeKind};
use eframe::egui::{self, RichText, Sense, Ui};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Level {
    Detected,
    Prepared,
    Recognized,
    Verified,
    Pending,
}

impl Level {
    fn label(self) -> &'static str {
        match self {
            Level::Detected => "Capacidad detectada",
            Level::Prepared => "Contexto preparado",
            Level::Recognized => "Reconocido por el runtime",
            Level::Verified => "Integración verificada",
            Level::Pending => "Pendiente",
        }
    }

    fn color(self) -> egui::Color32 {
        match self {
            Level::Verified => theme::SUCCESS,
            Level::Recognized => theme::ACCENT_LIGHT,
            Level::Detected | Level::Prepared => theme::WARN,
            Level::Pending => theme::ERROR,
        }
    }
}

struct VerificationItem {
    label: &'static str,
    level: Level,
    detail: &'static str,
}

fn verification_items(kind: RuntimeKind, info: &RuntimeInfo) -> Vec<VerificationItem> {
    let available = info.available;
    let when_available = |level: Level| {
        if available {
            level
        } else {
            Level::Pending
        }
    };
    let prompt_level = match kind {
        RuntimeKind::Opencode => when_available(Level::Recognized),
        RuntimeKind::Codex => when_available(Level::Recognized),
        RuntimeKind::Hermes => Level::Prepared,
    };
    let prompt_detail = match kind {
        RuntimeKind::Opencode => "se entrega al lanzar vía --prompt (tarea + skills + complejidad)",
        RuntimeKind::Codex => "se entrega al lanzar como argumento posicional del CLI",
        RuntimeKind::Hermes => "queda en el manifiesto; la entrega al runtime está pendiente (no verificada)",
    };
    let mcp_level = match kind {
        RuntimeKind::Opencode => when_available(Level::Verified),
        _ => Level::Pending,
    };
    let mcp_detail = match kind {
        RuntimeKind::Opencode => {
            "disabled se excluye vía OPENCODE_CONFIG por sesión (merge verificado); sin tocar la config global"
        }
        _ => "sin mecanismo por sesión: la política queda solo en el manifiesto",
    };
    let mcp_probe = match kind {
        RuntimeKind::Opencode => when_available(Level::Detected),
        _ => Level::Pending,
    };
    vec![
        VerificationItem {
            label: "Ejecutable y versión",
            level: if available {
                Level::Detected
            } else {
                Level::Pending
            },
            detail: "detectado en PATH con --version",
        },
        VerificationItem {
            label: "Directorio de trabajo",
            level: when_available(Level::Verified),
            detail: "el proceso se lanza con cwd = directorio efectivo (workspace o worktree elegido)",
        },
        VerificationItem {
            label: "Prompt inicial (tarea/skills/complejidad)",
            level: prompt_level,
            detail: prompt_detail,
        },
        VerificationItem {
            label: "Skills requeridas",
            level: Level::Prepared,
            detail: "listadas en prompt/manifiesto; el runtime las descubre por sí mismo y su uso depende del modelo",
        },
        VerificationItem {
            label: "Skills bajo demanda",
            level: Level::Prepared,
            detail: "disponibles para el runtime; AXWorkspace no las impone en el prompt",
        },
        VerificationItem {
            label: "Políticas MCP de sesión",
            level: mcp_level,
            detail: mcp_detail,
        },
        VerificationItem {
            label: "Sondeo de estado MCP",
            level: mcp_probe,
            detail: if kind == RuntimeKind::Opencode {
                "probe de solo lectura (opencode mcp list) contra la config global"
            } else {
                "no integrado para este runtime"
            },
        },
        VerificationItem {
            label: "Engram (contexto del proyecto)",
            level: Level::Prepared,
            detail: "sin integración propia: depende del cwd de la sesión; reconocimiento no verificado",
        },
        VerificationItem {
            label: "Serena (workspace/worktree)",
            level: Level::Prepared,
            detail: "opera sobre el cwd de la sesión (workspace o worktree); reconocimiento no verificado",
        },
        VerificationItem {
            label: "Complejidad FAST/STANDARD/DEEP",
            level: prompt_level,
            detail: "directiva de texto en el prompt inicial; no hay un parámetro nativo de esfuerzo por sesión",
        },
        VerificationItem {
            label: "Restricciones operativas",
            level: Level::Prepared,
            detail: "instrucciones en prompt/manifiesto; no son garantías técnicas de seguridad",
        },
    ]
}

impl GuiApp {
    pub(crate) fn render_runtimes(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        widgets::page_header(
            ui,
            "Runtimes",
            "Agentes locales detectados, con verificación por capacidad: nada se marca completo sin evidencia.",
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
                    let items = verification_items(info.runtime, info);
                    let pending = items
                        .iter()
                        .filter(|item| item.level == Level::Pending)
                        .count();
                    let verified = items
                        .iter()
                        .filter(|item| item.level == Level::Verified)
                        .count();
                    let recognized = items
                        .iter()
                        .filter(|item| item.level == Level::Recognized)
                        .count();
                    widgets::show_card(ui, theme::SURFACE, is_default, |ui| {
                        ui.horizontal(|ui| {
                            let (rect, _) =
                                ui.allocate_exact_size(egui::vec2(28.0, 28.0), Sense::hover());
                            ui.painter().rect_filled(
                                rect,
                                egui::CornerRadius::same(8),
                                if info.available {
                                    theme::accent_dim()
                                } else {
                                    theme::SURFACE_RAISED
                                },
                            );
                            paint(
                                ui.painter(),
                                rect.shrink(7.0),
                                Icon::Cpu,
                                if info.available {
                                    theme::ACCENT_LIGHT
                                } else {
                                    theme::TEXT_FAINT
                                },
                            );
                            ui.label(
                                RichText::new(runtime_label(info.runtime))
                                    .strong()
                                    .size(15.0)
                                    .color(theme::TEXT),
                            );
                            ui.label(
                                RichText::new(format!("· prioridad {}", info.priority))
                                    .small()
                                    .color(theme::TEXT_MUTED),
                            );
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
                            });
                        });

                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(format!(
                                "{} · {}",
                                info.version.as_deref().unwrap_or("sin versión"),
                                info.executable
                                    .as_deref()
                                    .map(|path| path.display().to_string())
                                    .unwrap_or_else(|| "no está en PATH".to_owned())
                            ))
                            .monospace()
                            .small()
                            .color(theme::TEXT_MUTED),
                        );
                        ui.label(
                            RichText::new(format!(
                                "{verified} verificadas · {recognized} reconocidas · {pending} pendientes de {} — ver verificación por capacidad",
                                items.len()
                            ))
                            .small()
                            .color(if pending == 0 && verified == items.len() {
                                theme::SUCCESS
                            } else {
                                theme::WARN
                            }),
                        );

                        egui::CollapsingHeader::new(
                            RichText::new("Verificación de integración (por capacidad)")
                                .small()
                                .color(theme::TEXT_MUTED),
                        )
                        .default_open(false)
                        .show(ui, |ui| {
                            for item in &items {
                                ui.horizontal_wrapped(|ui| {
                                    widgets::badge(ui, item.level.label(), item.level.color());
                                    ui.label(
                                        RichText::new(item.label)
                                            .small()
                                            .strong()
                                            .color(theme::TEXT),
                                    );
                                    ui.label(
                                        RichText::new(item.detail)
                                            .small()
                                            .color(theme::TEXT_MUTED),
                                    );
                                });
                            }
                        });

                        ui.add_space(6.0);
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
                    });
                    ui.add_space(8.0);
                }
            });
    }
}
