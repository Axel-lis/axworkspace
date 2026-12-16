//! Historial liviano de sesiones lanzadas por WSX (JSONL, sin credenciales ni prompts).
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionRecord {
    pub timestamp_ms: u64,
    pub workspace: String,
    pub workspace_path: PathBuf,
    pub runtime: String,
    pub profile: String,
    pub complexity: String,
    pub task: Option<String>,
    pub context_manifest: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    /// Directorio efectivo (worktree) cuando difiere de `workspace_path`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub working_directory: Option<PathBuf>,
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub fn sessions_path(state_dir: &Path) -> PathBuf {
    state_dir.join("sessions.jsonl")
}

pub fn append_session(state_dir: &Path, record: &SessionRecord) -> Result<PathBuf> {
    std::fs::create_dir_all(state_dir)
        .with_context(|| format!("no se pudo crear state_dir {}", state_dir.display()))?;
    let path = sessions_path(state_dir);
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .with_context(|| format!("no se pudo abrir {}", path.display()))?;
    serde_json::to_writer(&mut file, record)
        .with_context(|| format!("no se pudo escribir sesión en {}", path.display()))?;
    file.write_all(b"\n")?;
    file.flush()?;
    Ok(path)
}

pub fn list_sessions(state_dir: &Path) -> Result<Vec<SessionRecord>> {
    let path = sessions_path(state_dir);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(err) => return Err(err).with_context(|| format!("no se pudo leer {}", path.display())),
    };
    let mut sessions: Vec<SessionRecord> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    sessions.sort_by_key(|session| std::cmp::Reverse(session.timestamp_ms));
    Ok(sessions)
}

/// Formatea milisegundos Unix como `YYYY-MM-DD HH:MM:SS UTC`.
pub fn format_timestamp(ms: u64) -> String {
    let secs = ms / 1000;
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    let hour = rem / 3600;
    let minute = (rem % 3600) / 60;
    let second = rem % 60;
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02} UTC")
}

// Howard Hinnant's civil_from_days, adapted to return (year, month, day).
fn civil_from_days(days_since_epoch: i64) -> (i32, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    (year as i32, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_state(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "wsx-sessions-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ))
    }

    #[test]
    fn appends_and_lists_sessions() {
        let dir = temp_state("append");
        let first = SessionRecord {
            timestamp_ms: 1000,
            workspace: "demo".to_owned(),
            workspace_path: PathBuf::from("D:/demo"),
            runtime: "opencode".to_owned(),
            profile: "development".to_owned(),
            complexity: "standard".to_owned(),
            task: None,
            context_manifest: None,
            pid: Some(123),
            working_directory: None,
        };
        let second = SessionRecord {
            timestamp_ms: 2000,
            ..first.clone()
        };
        append_session(&dir, &first).unwrap();
        append_session(&dir, &second).unwrap();
        let listed = list_sessions(&dir).unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].timestamp_ms, 2000);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn formats_utc_timestamps() {
        assert_eq!(format_timestamp(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(
            format_timestamp(1_700_000_000_000),
            "2023-11-14 22:13:20 UTC"
        );
    }
}
