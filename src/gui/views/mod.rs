//! Vistas de AXWorkspace y helpers compartidos sobre el núcleo existente.
mod diagnostics;
mod mcps;
mod runtimes;
mod sessions;
mod settings;
mod skills;
mod workspaces;

use crate::config::{Assignment, Config, McpPolicy};
use crate::context::{assignment_matches, Complexity, Profile};
use crate::registry::{Skill, Workspace};
use eframe::egui::{self, Color32, FontId, RichText, TextStyle, Ui};
use eframe::egui::text::{LayoutJob, TextFormat};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkillFilter {
    All,
    Project,
    General,
    Infrastructure,
    Privileged,
}

impl SkillFilter {
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::Project,
        Self::General,
        Self::Infrastructure,
        Self::Privileged,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Todas",
            Self::Project => "Proyecto",
            Self::General => "General",
            Self::Infrastructure => "Infraestructura",
            Self::Privileged => "Privilegiadas",
        }
    }
}

pub fn matches_skill(skill: &Skill, assignment: &Assignment) -> bool {
    skill.dir_name.eq_ignore_ascii_case(&assignment.skill)
        || skill.name.eq_ignore_ascii_case(&assignment.skill)
}

pub fn skill_assignments<'a>(cfg: &'a Config, skill: &Skill) -> Vec<&'a Assignment> {
    cfg.assignments
        .iter()
        .filter(|assignment| matches_skill(skill, assignment))
        .collect()
}

pub fn workspace_assignments<'a>(
    cfg: &'a Config,
    workspace: &Workspace,
) -> Vec<&'a Assignment> {
    cfg.assignments
        .iter()
        .filter(|assignment| assignment_matches(workspace, assignment.workspace.as_deref()))
        .collect()
}

pub struct SkillCategories {
    pub project: bool,
    pub general: bool,
    pub infrastructure: bool,
    pub privileged: bool,
    pub pending: bool,
}

pub fn skill_categories(cfg: &Config, skill: &Skill) -> SkillCategories {
    let assignments = skill_assignments(cfg, skill);
    let project = assignments.iter().any(|a| a.workspace.is_some());
    let infrastructure = assignments.iter().any(|a| a.infrastructure);
    let general = assignments.is_empty()
        || assignments
            .iter()
            .any(|a| a.workspace.is_none() && !a.infrastructure);
    let pending = cfg
        .pending_skill_review
        .iter()
        .any(|name| name.eq_ignore_ascii_case(&skill.dir_name) || name.eq_ignore_ascii_case(&skill.name));
    SkillCategories {
        project,
        general,
        infrastructure,
        privileged: infrastructure,
        pending,
    }
}

pub fn skill_matches_filter(filter: SkillFilter, categories: &SkillCategories) -> bool {
    match filter {
        SkillFilter::All => true,
        SkillFilter::Project => categories.project,
        SkillFilter::General => categories.general,
        SkillFilter::Infrastructure => categories.infrastructure,
        SkillFilter::Privileged => categories.privileged,
    }
}

pub fn query_matches(query: &str, values: &[&str]) -> bool {
    query.is_empty()
        || values
            .iter()
            .any(|value| value.to_lowercase().contains(query))
}

pub fn github_url(remote: &str) -> Option<String> {
    let remote = remote.trim();
    if let Some(rest) = remote.strip_prefix("git@github.com:") {
        return Some(format!("https://github.com/{}", rest.trim_end_matches(".git")));
    }
    if let Some(rest) = remote.strip_prefix("ssh://git@github.com/") {
        return Some(format!("https://github.com/{}", rest.trim_end_matches(".git")));
    }
    if remote.starts_with("https://github.com/") {
        return Some(remote.trim_end_matches(".git").to_owned());
    }
    if remote.starts_with("http://github.com/") {
        return Some(remote.replacen("http://", "https://", 1).trim_end_matches(".git").to_owned());
    }
    None
}

pub fn mcp_description(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    if lower.contains("context7") {
        "Documentación actualizada de librerías, frameworks y APIs."
    } else if lower.contains("engram") {
        "Memoria persistente y contexto entre sesiones."
    } else if lower.contains("github") {
        "Repositorios, issues, pull requests y revisión en GitHub."
    } else if lower.contains("playwright") {
        "Automatización y verificación de navegadores."
    } else if lower.contains("serena") {
        "Exploración, búsqueda y edición asistida de código."
    } else if lower.contains("mysql") {
        "Acceso de lectura controlado a bases MySQL."
    } else {
        "Servidor MCP configurado para el runtime."
    }
}

pub fn mcp_policy_label(policy: McpPolicy) -> &'static str {
    match policy {
        McpPolicy::Base => "Base",
        McpPolicy::OnDemand => "Bajo demanda",
        McpPolicy::Disabled => "Deshabilitada",
    }
}

pub fn parse_complexity(value: &str) -> Option<Complexity> {
    match value.to_ascii_lowercase().as_str() {
        "fast" => Some(Complexity::Fast),
        "standard" => Some(Complexity::Standard),
        "deep" => Some(Complexity::Deep),
        _ => None,
    }
}

pub fn parse_profile(value: &str) -> Option<Profile> {
    match value.to_ascii_lowercase().as_str() {
        "development" => Some(Profile::Development),
        "review" => Some(Profile::Review),
        "debug" => Some(Profile::Debug),
        "deploy" => Some(Profile::Deploy),
        "infrastructure" => Some(Profile::Infrastructure),
        _ => None,
    }
}

fn strip_frontmatter(raw: &str) -> &str {
    let trimmed = raw.trim_start_matches('\u{feff}');
    if !trimmed.starts_with("---") {
        return trimmed;
    }
    let mut lines = trimmed.lines();
    let _ = lines.next();
    for line in lines.by_ref() {
        if line.trim() == "---" {
            // Offset is recomputed from the remaining iterator by joining is wasteful;
            // find the second delimiter in the original string instead.
            break;
        }
    }
    if let Some(first_end) = trimmed.find('\n') {
        if let Some(second) = trimmed[first_end + 1..].find("\n---") {
            let body_start = first_end + 1 + second + 4;
            return trimmed[body_start..].trim_start();
        }
    }
    trimmed
}

fn inline_job(text: &str, base_font: FontId, base_color: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    let mut rest = text;
    while !rest.is_empty() {
        if let Some(stripped) = rest.strip_prefix("**") {
            if let Some(end) = stripped.find("**") {
                let fmt = TextFormat {
                    font_id: base_font.clone(),
                    color: base_color,
                    ..Default::default()
                };
                job.append(&stripped[..end], 0.0, fmt);
                rest = &stripped[end + 2..];
                continue;
            }
        }
        if let Some(stripped) = rest.strip_prefix('`') {
            if let Some(end) = stripped.find('`') {
                let fmt = TextFormat {
                    font_id: FontId::monospace(base_font.size * 0.92),
                    color: Color32::from_rgb(165, 180, 252),
                    ..Default::default()
                };
                job.append(&stripped[..end], 0.0, fmt);
                rest = &stripped[end + 1..];
                continue;
            }
        }
        if let Some(stripped) = rest.strip_prefix('*') {
            if !stripped.starts_with('*') {
                if let Some(end) = stripped.find('*') {
                    let fmt = TextFormat {
                        font_id: base_font.clone(),
                        color: base_color,
                        italics: true,
                        ..Default::default()
                    };
                    job.append(&stripped[..end], 0.0, fmt);
                    rest = &stripped[end + 1..];
                    continue;
                }
            }
        }
        let next = rest[1..]
            .find(['*', '`'])
            .map(|idx| idx + 1)
            .unwrap_or(rest.len());
        let fmt = TextFormat {
            font_id: base_font.clone(),
            color: base_color,
            ..Default::default()
        };
        job.append(&rest[..next], 0.0, fmt);
        rest = &rest[next..];
    }
    job
}

fn plain_text(text: &str) -> String {
    text.replace(['*', '`'], "").trim().to_owned()
}

pub fn render_markdown(ui: &mut Ui, raw: &str) {
    let body = strip_frontmatter(raw);
    let mut paragraph: Vec<String> = vec![];
    let mut code: Vec<String> = vec![];
    let mut in_code = false;

    let flush_paragraph = |ui: &mut Ui, paragraph: &mut Vec<String>| {
        if paragraph.is_empty() {
            return;
        }
        let text = paragraph.join(" ");
        let job = inline_job(
            text.trim(),
            FontId::proportional(13.5),
            Color32::from_rgb(226, 232, 240),
        );
        ui.add(egui::Label::new(job).wrap());
        paragraph.clear();
    };

    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            if in_code {
                let text = code.join("\n");
                egui::Frame::new()
                    .fill(Color32::from_rgb(15, 17, 22))
                    .stroke(egui::Stroke::new(1.0, Color32::from_rgb(48, 52, 62)))
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(text).monospace().color(Color32::from_rgb(226, 232, 240)),
                            )
                            .wrap(),
                        );
                    });
                code.clear();
                in_code = false;
            } else {
                flush_paragraph(ui, &mut paragraph);
                in_code = true;
            }
            continue;
        }
        if in_code {
            code.push(line.to_owned());
            continue;
        }
        if trimmed.is_empty() {
            flush_paragraph(ui, &mut paragraph);
            ui.add_space(4.0);
            continue;
        }
        if trimmed == "---" || trimmed == "***" {
            flush_paragraph(ui, &mut paragraph);
            ui.separator();
            continue;
        }
        if let Some(heading) = trimmed.strip_prefix("###### ") {
            flush_paragraph(ui, &mut paragraph);
            ui.label(RichText::new(heading).strong().color(Color32::from_rgb(241, 245, 249)));
            continue;
        }
        if let Some(heading) = trimmed.strip_prefix("##### ") {
            flush_paragraph(ui, &mut paragraph);
            ui.label(RichText::new(heading).strong().color(Color32::from_rgb(241, 245, 249)));
            continue;
        }
        if let Some(heading) = trimmed.strip_prefix("#### ") {
            flush_paragraph(ui, &mut paragraph);
            ui.label(RichText::new(heading).strong().size(15.0).color(Color32::from_rgb(241, 245, 249)));
            continue;
        }
        if let Some(heading) = trimmed.strip_prefix("### ") {
            flush_paragraph(ui, &mut paragraph);
            ui.add_space(6.0);
            ui.label(RichText::new(heading).strong().size(15.0).color(Color32::from_rgb(165, 180, 252)));
            continue;
        }
        if let Some(heading) = trimmed.strip_prefix("## ") {
            flush_paragraph(ui, &mut paragraph);
            ui.add_space(8.0);
            ui.label(RichText::new(heading).strong().size(16.0).color(Color32::from_rgb(241, 245, 249)));
            continue;
        }
        if let Some(heading) = trimmed.strip_prefix("# ") {
            flush_paragraph(ui, &mut paragraph);
            ui.add_space(8.0);
            ui.label(RichText::new(heading).strong().size(18.0).color(Color32::from_rgb(241, 245, 249)));
            continue;
        }
        if let Some(item) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("+ "))
        {
            flush_paragraph(ui, &mut paragraph);
            ui.horizontal(|ui| {
                ui.label(RichText::new("•").color(Color32::from_rgb(99, 102, 241)).strong());
                ui.add(egui::Label::new(inline_job(item, FontId::proportional(13.5), Color32::from_rgb(226, 232, 240))).wrap());
            });
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("> ") {
            flush_paragraph(ui, &mut paragraph);
            ui.horizontal(|ui| {
                ui.label(RichText::new("│").color(Color32::from_rgb(99, 102, 241)));
                ui.add(egui::Label::new(plain_text(rest)).wrap());
            });
            continue;
        }
        // Lista numerada simple: "1. texto"
        let numbered = trimmed
            .split_once(". ")
            .filter(|(head, _)| !head.is_empty() && head.chars().all(|c| c.is_ascii_digit()));
        if let Some((number, item)) = numbered {
            flush_paragraph(ui, &mut paragraph);
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{number}.")).color(Color32::from_rgb(99, 102, 241)).strong());
                ui.add(egui::Label::new(inline_job(item, FontId::proportional(13.5), Color32::from_rgb(226, 232, 240))).wrap());
            });
            continue;
        }
        paragraph.push(trimmed.to_owned());
    }
    flush_paragraph(ui, &mut paragraph);
    if in_code && !code.is_empty() {
        ui.monospace(code.join("\n"));
    }
    let _ = TextStyle::Body;
}
