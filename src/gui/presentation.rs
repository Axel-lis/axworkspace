//! Deterministic, non-authoritative presentation of historical memory text.
use crate::memory::Summary;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sections {
    pub goal: Option<String>,
    pub accomplished: Option<String>,
    pub discoveries: Option<String>,
    pub next: Option<String>,
    pub files: Option<String>,
    pub instructions: Option<String>,
    pub blockers: Option<String>,
}
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CardPresentation {
    pub project_name: String,
    pub headline: Option<String>,
    pub accomplishment: Option<String>,
    pub next_step: Option<String>,
    pub recorded_at: String,
    pub summary_count: Option<i64>,
    pub source_reference: i64,
    pub sections: Sections,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Goal,
    Accomplished,
    Discoveries,
    Next,
    Files,
    Instructions,
    Blockers,
    Other,
}
fn kind(title: &str) -> Kind {
    let text = title
        .trim()
        .trim_matches('*')
        .trim()
        .trim_end_matches(':')
        .trim()
        .trim_matches('*')
        .trim()
        .to_lowercase();
    match text.as_str() {
        "goal" | "objective" | "objetivo" | "objetivos" => Kind::Goal,
        "accomplished" | "achievements" | "completed" | "realizado" | "logros" | "completado"
        | "trabajo realizado" => Kind::Accomplished,
        "discoveries" | "discovery" | "descubrimientos" | "hallazgos" => Kind::Discoveries,
        "next steps"
        | "next step"
        | "pr\u{f3}ximos pasos"
        | "proximos pasos"
        | "siguientes pasos" => Kind::Next,
        "relevant files" | "archivos relevantes" => Kind::Files,
        "instructions" | "instrucciones" => Kind::Instructions,
        "blockers" | "blocker" | "bloqueos" | "bloqueantes" => Kind::Blockers,
        _ => Kind::Other,
    }
}
fn heading(line: &str) -> Option<(Kind, &str)> {
    let mut t = line.trim();
    if let Some(rest) = t.strip_prefix("- ").or_else(|| t.strip_prefix("+ ")) {
        t = rest.trim();
    }
    let digits = t.bytes().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 {
        if let Some(rest) = t
            .get(digits..)
            .and_then(|x| x.strip_prefix(". ").or_else(|| x.strip_prefix(") ")))
        {
            t = rest.trim();
        }
    }
    if let Some(rest) = t.strip_prefix('#') {
        let rest = rest.trim_start_matches('#').trim();
        if let Some((label, inline)) = rest.split_once(':') {
            let k = kind(label);
            if k != Kind::Other {
                return Some((k, inline.trim()));
            }
        }
        return Some((kind(rest), ""));
    }
    if let Some(rest) = t.strip_prefix("**") {
        if let Some(end) = rest.find("**") {
            let title = rest[..end].trim().trim_end_matches(':');
            let tail = rest[end + 2..].trim_start().trim_start_matches(':').trim();
            return Some((kind(title), tail));
        }
    }
    None
}
fn clean_line(s: &str) -> String {
    let mut t = s.trim();
    if let Some(rest) = t
        .strip_prefix("- ")
        .or_else(|| t.strip_prefix("* "))
        .or_else(|| t.strip_prefix("+ "))
    {
        t = rest.trim();
    }
    let digit_count = t.bytes().take_while(|c| c.is_ascii_digit()).count();
    if digit_count > 0 {
        if let Some(rest) = t
            .get(digit_count..)
            .and_then(|x| x.strip_prefix(". ").or_else(|| x.strip_prefix(") ")))
        {
            t = rest.trim();
        }
    }
    let plain = t.replace("**", "").replace('`', "");
    let mut out = String::new();
    let mut rest = plain.as_str();
    while let Some(start) = rest.find('[') {
        let Some(mid_rel) = rest[start + 1..].find("](") else {
            break;
        };
        let mid = start + 1 + mid_rel;
        let Some(end_rel) = rest[mid + 2..].find(')') else {
            break;
        };
        let end = mid + 2 + end_rel;
        out.push_str(&rest[..start]);
        out.push_str(&rest[start + 1..mid]);
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out.trim().to_owned()
}
fn add(dst: &mut Option<String>, value: &str) {
    let t = clean_line(value);
    if t.is_empty() {
        return;
    }
    match dst {
        Some(v) => {
            v.push('\n');
            v.push_str(&t)
        }
        None => *dst = Some(t),
    }
}
fn add_kind(s: &mut Sections, k: Kind, line: &str) {
    match k {
        Kind::Goal => add(&mut s.goal, line),
        Kind::Accomplished => add(&mut s.accomplished, line),
        Kind::Discoveries => add(&mut s.discoveries, line),
        Kind::Next => add(&mut s.next, line),
        Kind::Files => add(&mut s.files, line),
        Kind::Instructions => add(&mut s.instructions, line),
        Kind::Blockers => add(&mut s.blockers, line),
        Kind::Other => {}
    }
}
pub fn parse(raw: &str) -> (Sections, Option<String>) {
    let mut s = Sections::default();
    let mut current = Kind::Other;
    let mut fallback = None;
    let mut any_heading = false;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some((k, inline)) = heading(trimmed) {
            any_heading = true;
            current = k;
            if !inline.is_empty() {
                add_kind(&mut s, k, inline);
            }
            continue;
        }
        if !any_heading && fallback.is_none() {
            let c = clean_line(trimmed);
            if !c.is_empty() {
                fallback = Some(c);
            }
        }
        add_kind(&mut s, current, trimmed);
    }
    (s, fallback)
}
fn first_line(x: &Option<String>) -> Option<String> {
    x.as_deref()
        .and_then(|s| s.lines().map(str::trim).find(|x| !x.is_empty()))
        .map(str::to_owned)
}
fn generic_title(s: &str) -> bool {
    let t = s.trim().to_lowercase();
    t.starts_with("session summary:")
        || t.starts_with("resumen de sesi\u{f3}n:")
        || t.starts_with("resumen de sesion:")
        || t == "session summary"
}
fn no_next(s: &str) -> bool {
    let t = s.trim().trim_end_matches(['.', '!', ' ']).to_lowercase();
    matches!(
        t.as_str(),
        "none"
            | "none for the requested scope"
            | "task complete"
            | "no next steps"
            | "no next steps recorded"
            | "ninguno"
            | "ninguna"
            | "ninguno para el alcance solicitado"
            | "sin pr\u{f3}ximos pasos"
            | "sin proximos pasos"
            | "sin pr\u{f3}ximos pasos registrados"
            | "sin proximos pasos registrados"
    )
}
pub fn present(summary: &Summary, project: &str, count: Option<i64>) -> CardPresentation {
    let raw = summary
        .full_content
        .as_deref()
        .or(summary.preview.as_deref())
        .unwrap_or("");
    let (sections, fallback) = parse(raw);
    let title = summary
        .title
        .as_deref()
        .filter(|s| !s.trim().is_empty() && !generic_title(s))
        .map(clean_line);
    let headline = title
        .or_else(|| sections.goal.clone())
        .or_else(|| first_line(&sections.accomplished))
        .or_else(|| first_line(&sections.discoveries))
        .or(fallback);
    let mut accomplishment = sections
        .accomplished
        .clone()
        .or_else(|| sections.discoveries.clone());
    if accomplishment.as_ref() == headline.as_ref() {
        accomplishment = None;
    }
    let next_step = sections.next.clone().map(|x| {
        if no_next(&x)
            && sections
                .next
                .as_deref()
                .is_some_and(|v| v.lines().count() == 1)
        {
            "Sin pr\u{f3}ximos pasos registrados".to_owned()
        } else {
            x
        }
    });
    CardPresentation {
        project_name: project.into(),
        headline,
        accomplishment,
        next_step,
        recorded_at: summary.created_at.clone(),
        summary_count: count,
        source_reference: summary.id,
        sections,
    }
}
/// Shorten at a word boundary; never discard text in the underlying model.
pub fn compact(s: &str, max: usize) -> String {
    let multiline = s.lines().count() > 1;
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if multiline || s.chars().count() <= max {
        return s;
    }
    // Do not truncate text containing a qualification that could change meaning.
    let lower = format!(" {} ", s.to_lowercase());
    if [
        " no ",
        " sin ",
        " salvo ",
        " excepto ",
        " pero ",
        " aunque ",
        " hasta ",
        " cuando ",
        " solo ",
        " s\u{f3}lo ",
        " siempre que ",
        " sujeto ",
        " depende ",
        " si ",
        " except ",
        " unless ",
        " without ",
        " not ",
        " but ",
        " however ",
        " until ",
        " requires ",
        " depends ",
        " pending ",
        " only ",
        " if ",
        " pendiente",
        " no.",
    ]
    .iter()
    .any(|x| lower.contains(x))
    {
        return s;
    }
    let head: String = s.chars().take(max).collect();
    let shortened = head
        .rsplit_once(' ')
        .map(|(x, _)| x)
        .filter(|x| x.chars().count() >= max / 2)
        .unwrap_or(&head);
    format!("{shortened}\u{2026}")
}
pub fn date(s: &str) -> String {
    let b = s.as_bytes();
    if b.len() != 19
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b' '
        || b[13] != b':'
        || b[16] != b':'
        || b.iter()
            .enumerate()
            .any(|(i, c)| ![4, 7, 10, 13, 16].contains(&i) && !c.is_ascii_digit())
    {
        return s.to_owned();
    }
    let months = [
        "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
    ];
    let Some(month) = s
        .get(5..7)
        .and_then(|x| x.parse::<usize>().ok())
        .filter(|x| (1..=12).contains(x))
    else {
        return s.to_owned();
    };
    format!(
        "{} {} {} \u{b7} {}",
        &s[8..10],
        months[month - 1],
        &s[..4],
        &s[11..16]
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn structured_and_conditions() {
        let (s,_)=parse("## Goal\n- Revisar seguridad\n**Accomplished:** No se despleg\u{f3} sin aprobaci\u{f3}n.\n## Next Steps\n1. Validar si el entorno responde.\n## Instructions\nNo actuar sin permiso\n## Relevant Files\na.rs");
        assert_eq!(s.goal.as_deref(), Some("Revisar seguridad"));
        assert_eq!(
            s.accomplished.as_deref(),
            Some("No se despleg\u{f3} sin aprobaci\u{f3}n.")
        );
        assert_eq!(s.next.as_deref(), Some("Validar si el entorno responde."));
        assert_eq!(s.instructions.as_deref(), Some("No actuar sin permiso"));
    }
    #[test]
    fn explicit_no_next_only() {
        assert!(no_next("Task complete."));
        assert!(no_next("Ninguno para el alcance solicitado."));
        assert!(!no_next("Task complete. If approved, deploy."));
        assert!(!no_next("Ninguno, salvo validar seguridad."));
    }
    #[test]
    fn fallback_and_exclusions() {
        let (s, f) = parse("## Instructions\nno tocar\n## Relevant Files\narchivo.rs");
        assert!(s.goal.is_none());
        assert!(f.is_none());
        let (_, f) = parse("Texto libre sin estructura.");
        assert_eq!(f.as_deref(), Some("Texto libre sin estructura."));
    }
    #[test]
    fn unicode_and_date() {
        assert_eq!(date("2026-12-19 14:52:06"), "19 dic 2026 \u{b7} 14:52");
        assert_eq!(
            compact("\u{e1}rbol prueba larga", 12),
            "\u{e1}rbol prueba\u{2026}"
        );
        assert_eq!(date("unknown"), "unknown");
    }
    fn fixture(raw: &str) -> Summary {
        Summary {
            id: 5,
            project: "sample".into(),
            title: Some("Session summary: sample".into()),
            created_at: "2026-12-19 14:52:06".into(),
            preview: None,
            next_step: None,
            goal: None,
            accomplished: None,
            relevant_files: None,
            full_content: Some(raw.into()),
        }
    }
    #[test]
    fn no_steps_is_not_inferred_when_conditions_exist() {
        let p=present(&fixture("## Goal\nInvestigar\n## Next Steps\nTask complete.\nSi se aprueba, verificar seguridad."),"sample",Some(2));
        assert_eq!(
            p.next_step.as_deref(),
            Some("Task complete.\nSi se aprueba, verificar seguridad.")
        );
        let p = present(
            &fixture("## Next Steps\nNinguno para el alcance solicitado."),
            "sample",
            None,
        );
        assert_eq!(
            p.next_step.as_deref(),
            Some("Sin pr\u{f3}ximos pasos registrados")
        );
    }
    #[test]
    fn bold_numbered_headings_and_meaningful_restriction() {
        let (s,_)=parse("1. **Objetivo:** Revisar permiso\n## **Descubrimientos**\n- No se pudo verificar el acceso.");
        assert_eq!(s.goal.as_deref(), Some("Revisar permiso"));
        assert_eq!(
            s.discoveries.as_deref(),
            Some("No se pudo verificar el acceso.")
        );
        let text="Se completo una prueba extensa con muchos detalles y resultados secundarios pero no se autorizo produccion";
        assert_eq!(compact(text, 30), text);
    }
    #[test]
    fn removes_link_markup_but_preserves_words() {
        assert_eq!(
            clean_line("- Revisar [gu\u{ed}a](https://example.invalid) sin deploy"),
            "Revisar gu\u{ed}a sin deploy"
        );
    }
    #[test]
    fn inline_markdown_heading_is_recognized() {
        let (s, _) = parse("## Goal: Keep data safe\n## Next Steps: Review access");
        assert_eq!(s.goal.as_deref(), Some("Keep data safe"));
        assert_eq!(s.next.as_deref(), Some("Review access"));
    }
}
