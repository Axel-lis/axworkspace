//! MCP Registry: configuración detectada + política personal + estado real del runtime.
use crate::config::{Config, McpPolicy};
use crate::runtime::{executable_for, run_output, strip_ansi, RuntimeKind};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum McpStatus {
    Connected,
    Error,
    Unverified,
    Disabled,
}

impl std::fmt::Display for McpStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Connected => "connected",
            Self::Error => "error",
            Self::Unverified => "unverified",
            Self::Disabled => "disabled",
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpInfo {
    pub name: String,
    pub configured: bool,
    pub source: String,
    pub transport: String,
    pub config_enabled: Option<bool>,
    pub effective_enabled: bool,
    pub policy: McpPolicy,
    pub status: McpStatus,
    pub detail: String,
}

#[derive(Debug, Clone)]
struct McpEntry {
    name: String,
    transport: String,
    enabled: Option<bool>,
}

/// Lee la sección `mcp` de opencode.json sin interpretar ni exponer variables de entorno.
fn load_opencode_entries(cfg: &Config) -> Result<Vec<McpEntry>> {
    let path = cfg.opencode_config_path();
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(err) => return Err(err).with_context(|| format!("no se pudo leer {}", path.display())),
    };
    let root: Value = serde_json::from_str(&text)
        .with_context(|| format!("JSON inválido en {}", path.display()))?;
    let Some(servers) = root.get("mcp").and_then(Value::as_object) else {
        return Ok(vec![]);
    };
    let mut entries: Vec<McpEntry> = servers
        .iter()
        .map(|(name, value)| McpEntry {
            name: name.clone(),
            transport: value
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_owned(),
            enabled: value.get("enabled").and_then(Value::as_bool),
        })
        .collect();
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(entries)
}

pub fn configured_names(cfg: &Config) -> Result<Vec<String>> {
    Ok(load_opencode_entries(cfg)?
        .into_iter()
        .map(|entry| entry.name)
        .collect())
}

struct Probe {
    statuses: BTreeMap<String, (McpStatus, String)>,
    error: Option<String>,
}

fn probe_opencode() -> Probe {
    let Some(executable) = executable_for(RuntimeKind::Opencode) else {
        return Probe {
            statuses: BTreeMap::new(),
            error: Some("runtime OpenCode no detectado en PATH".to_owned()),
        };
    };
    let output = match run_output(&executable, &["mcp", "list"]) {
        Ok(output) => output,
        Err(err) => {
            return Probe {
                statuses: BTreeMap::new(),
                error: Some(format!("no se pudo ejecutar opencode mcp list: {err}")),
            };
        }
    };
    let mut combined = String::from_utf8_lossy(&output.stdout).into_owned();
    combined.push_str(&String::from_utf8_lossy(&output.stderr));
    let statuses = parse_opencode_mcp_list(&combined);
    let error = if statuses.is_empty() {
        Some(if output.status.success() {
            "opencode mcp list no reportó servidores".to_owned()
        } else {
            format!("opencode mcp list terminó con {}", output.status)
        })
    } else {
        None
    };
    Probe { statuses, error }
}

fn clean_box_line(raw: &str) -> &str {
    raw.trim_matches(|c: char| c.is_whitespace() || "│●┌└├─".contains(c))
}

/// Parsea la salida de `opencode mcp list` (con o sin ANSI).
fn parse_opencode_mcp_list(output: &str) -> BTreeMap<String, (McpStatus, String)> {
    let clean = strip_ansi(output);
    let mut map: BTreeMap<String, (McpStatus, String)> = BTreeMap::new();
    let mut awaiting_detail: Option<String> = None;
    for raw in clean.lines() {
        let line = clean_box_line(raw);
        if line.is_empty() {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        let check = tokens
            .iter()
            .position(|token| *token == "✓" || *token == "✗");
        if let Some(pos) = check {
            let Some(name) = tokens.get(pos + 1) else {
                continue;
            };
            let word = tokens.get(pos + 2).copied().unwrap_or("unknown");
            let status = if tokens[pos] == "✓" && word.eq_ignore_ascii_case("connected") {
                McpStatus::Connected
            } else {
                McpStatus::Error
            };
            let detail = tokens[pos + 2..].join(" ");
            map.insert((*name).to_owned(), (status, detail));
            awaiting_detail = Some((*name).to_owned());
        } else if let Some(name) = awaiting_detail.take() {
            if let Some((status, detail)) = map.get_mut(&name) {
                if *status == McpStatus::Connected || *status == McpStatus::Error {
                    *detail = line.to_owned();
                }
            }
        }
    }
    map
}

fn policy_for(cfg: &Config, name: &str) -> McpPolicy {
    cfg.mcp_policies
        .get(name)
        .copied()
        .unwrap_or(McpPolicy::OnDemand)
}

/// Construye el registro MCP. `probe=true` consulta el estado real de OpenCode.
pub fn detect_mcps(cfg: &Config, probe: bool) -> Result<Vec<McpInfo>> {
    let entries = load_opencode_entries(cfg)?;
    let probe = if probe {
        probe_opencode()
    } else {
        Probe {
            statuses: BTreeMap::new(),
            error: None,
        }
    };

    let mut infos: BTreeMap<String, McpInfo> = BTreeMap::new();
    for entry in entries {
        let policy = policy_for(cfg, &entry.name);
        let effective_enabled = policy != McpPolicy::Disabled && entry.enabled.unwrap_or(true);
        let (status, default_detail) = if policy == McpPolicy::Disabled {
            (McpStatus::Disabled, "política: disabled".to_owned())
        } else if let Some((status, detail)) = probe.statuses.get(&entry.name) {
            (*status, detail.clone())
        } else {
            (
                McpStatus::Unverified,
                probe
                    .error
                    .clone()
                    .unwrap_or_else(|| "sin estado reportado por OpenCode".to_owned()),
            )
        };
        infos.insert(
            entry.name.clone(),
            McpInfo {
                name: entry.name,
                configured: true,
                source: "opencode.json".to_owned(),
                transport: entry.transport,
                config_enabled: entry.enabled,
                effective_enabled,
                policy,
                status,
                detail: default_detail,
            },
        );
    }

    // Políticas configuradas para servidores que no están presentes en opencode.json.
    for (name, policy) in &cfg.mcp_policies {
        if infos.contains_key(name) {
            continue;
        }
        let disabled = *policy == McpPolicy::Disabled;
        infos.insert(
            name.clone(),
            McpInfo {
                name: name.clone(),
                configured: false,
                source: "config personal".to_owned(),
                transport: "-".to_owned(),
                config_enabled: None,
                effective_enabled: !disabled,
                policy: *policy,
                status: if disabled {
                    McpStatus::Disabled
                } else {
                    McpStatus::Unverified
                },
                detail: if disabled {
                    "política: disabled".to_owned()
                } else {
                    "no configurado en opencode.json".to_owned()
                },
            },
        );
    }

    Ok(infos.into_values().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_opencode_status_output() {
        let raw = "\u{1b}[90m┌\u{1b}[39m  MCP Servers\n\
                   \u{1b}[90m│\u{1b}[39m\n\
                   \u{1b}[34m●\u{1b}[39m  ✓ context7 \u{1b}[90mconnected\n\
                   \u{1b}[90m│\u{1b}[39m      https://mcp.example/mcp\n\
                   \u{1b}[34m●\u{1b}[39m  ✗ mysql-readonly \u{1b}[90mfailed\n\
                   \u{1b}[90m│\u{1b}[39m      MCP error -32000: Connection closed\n\
                   \u{1b}[90m└\u{1b}[39m  2 server(s)\n";
        let parsed = parse_opencode_mcp_list(raw);
        assert_eq!(parsed["context7"].0, McpStatus::Connected);
        assert_eq!(parsed["context7"].1, "https://mcp.example/mcp");
        assert_eq!(parsed["mysql-readonly"].0, McpStatus::Error);
        assert!(parsed["mysql-readonly"].1.contains("MCP error -32000"));
    }
}
