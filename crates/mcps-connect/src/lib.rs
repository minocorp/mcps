pub mod antigravity;
pub mod claude;
pub mod codex;
pub mod cursor;
pub mod opencode;
pub mod pi;

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub type Result<T> = std::result::Result<T, ConnectError>;

#[derive(Debug, Error)]
pub enum ConnectError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("toml error: {0}")]
    Toml(#[from] toml_edit::TomlError),
    #[error("unknown agent: {0}")]
    UnknownAgent(String),
    #[error("home directory not found")]
    NoHomeDir,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentTarget {
    Antigravity,
    Claude,
    Codex,
    Cursor,
    Opencode,
    Pi,
}

impl AgentTarget {
    pub const ALL: [Self; 6] = [
        Self::Antigravity,
        Self::Claude,
        Self::Codex,
        Self::Cursor,
        Self::Opencode,
        Self::Pi,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Antigravity => "antigravity",
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Cursor => "cursor",
            Self::Opencode => "opencode",
            Self::Pi => "pi",
        }
    }

    pub fn parse(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "antigravity" | "agy" => Ok(Self::Antigravity),
            "claude" | "claude-code" => Ok(Self::Claude),
            "codex" => Ok(Self::Codex),
            "cursor" => Ok(Self::Cursor),
            "opencode" => Ok(Self::Opencode),
            "pi" => Ok(Self::Pi),
            other => Err(ConnectError::UnknownAgent(other.to_owned())),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredServer {
    pub source: AgentTarget,
    pub slug: String,
    pub url: Option<String>,
    pub command: Option<String>,
    pub args: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ConnectOptions {
    pub mcp_url: String,
    pub bearer_token: Option<String>,
    pub dry_run: bool,
    pub clean_names: Vec<String>,
    pub install_pi_skill: bool,
}

#[derive(Debug, Clone)]
pub struct ConnectOutcome {
    pub target: AgentTarget,
    pub path: PathBuf,
    pub changed: bool,
    pub backup_path: Option<PathBuf>,
    pub preview: String,
}

pub fn home_dir() -> Result<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or(ConnectError::NoHomeDir)
}

pub fn detect_installed(home: &Path) -> Vec<AgentTarget> {
    AgentTarget::ALL
        .into_iter()
        .filter(|t| is_detected(*t, home))
        .collect()
}

pub fn is_detected(target: AgentTarget, home: &Path) -> bool {
    match target {
        AgentTarget::Antigravity => home.join(".gemini").exists(),
        AgentTarget::Claude => home.join(".claude").exists() || home.join(".claude.json").exists(),
        AgentTarget::Codex => home.join(".codex").exists(),
        AgentTarget::Cursor => home.join(".cursor").exists(),
        AgentTarget::Opencode => home.join(".config/opencode").exists(),
        AgentTarget::Pi => home.join(".pi").exists() || home.join(".agents/skills").exists(),
    }
}

pub fn discover_all(home: &Path) -> Result<Vec<DiscoveredServer>> {
    let mut out = Vec::new();
    out.extend(antigravity::discover(home)?);
    out.extend(claude::discover(home)?);
    out.extend(codex::discover(home)?);
    out.extend(cursor::discover(home)?);
    out.extend(opencode::discover(home)?);
    out.extend(pi::discover(home)?);
    Ok(out)
}

pub fn connect_target(
    target: AgentTarget,
    home: &Path,
    opts: &ConnectOptions,
) -> Result<ConnectOutcome> {
    match target {
        AgentTarget::Antigravity => antigravity::connect(home, opts),
        AgentTarget::Claude => claude::connect(home, opts),
        AgentTarget::Codex => codex::connect(home, opts),
        AgentTarget::Cursor => cursor::connect(home, opts),
        AgentTarget::Opencode => opencode::connect(home, opts),
        AgentTarget::Pi => pi::connect(home, opts),
    }
}

pub fn atomic_write_with_backup(
    home: &Path,
    target_path: &Path,
    content: &str,
    dry_run: bool,
) -> Result<Option<PathBuf>> {
    if dry_run {
        return Ok(None);
    }

    let mut backup_path = None;
    if target_path.exists() {
        let backups_dir = home.join(".local/share/mcps/backups");
        fs::create_dir_all(&backups_dir)?;
        let ts = Utc::now().format("%Y%m%dT%H%M%SZ");
        let name = target_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("config");
        let backup = backups_dir.join(format!("{ts}-{name}"));
        fs::copy(target_path, &backup)?;
        backup_path = Some(backup);
    }

    if let Some(parent) = target_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let tmp_path = target_path.with_extension("mcps.tmp");
    let mut file = fs::File::create(&tmp_path)?;
    file.write_all(content.as_bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(&tmp_path, target_path)?;
    Ok(backup_path)
}

pub fn parse_json_or_empty(path: &Path) -> Result<serde_json::Value> {
    if !path.exists() {
        return Ok(serde_json::json!({}));
    }
    let raw = fs::read_to_string(path)?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(serde_json::json!({}));
    }
    let stripped = strip_jsonc_comments(trimmed);
    Ok(serde_json::from_str(&stripped)?)
}

pub fn strip_jsonc_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    let mut in_string = false;
    let mut escaped = false;

    while i < chars.len() {
        let Some(&c) = chars.get(i) else {
            break;
        };
        if in_string {
            out.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if c == '"' {
            in_string = true;
            out.push(c);
            i += 1;
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            i += 2;
            while i < chars.len() && chars.get(i) != Some(&'\n') {
                i += 1;
            }
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < chars.len()
                && !(chars.get(i) == Some(&'*') && chars.get(i + 1) == Some(&'/'))
            {
                i += 1;
            }
            i += 2;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

pub fn discover_from_mcp_servers_map(
    source: AgentTarget,
    root: &serde_json::Value,
    key: &str,
) -> Vec<DiscoveredServer> {
    let Some(map) = root.get(key).and_then(serde_json::Value::as_object) else {
        return Vec::new();
    };
    map.iter()
        .filter(|(name, _)| name.as_str() != "mcps")
        .map(|(name, cfg)| {
            let url = cfg
                .get("url")
                .or_else(|| cfg.get("httpUrl"))
                .and_then(serde_json::Value::as_str)
                .map(ToOwned::to_owned);
            let command = cfg
                .get("command")
                .and_then(serde_json::Value::as_str)
                .map(ToOwned::to_owned);
            let args = cfg
                .get("args")
                .and_then(serde_json::Value::as_array)
                .map_or_default(|arr| {
                    arr.iter()
                        .filter_map(serde_json::Value::as_str)
                        .map(ToOwned::to_owned)
                        .collect()
                });
            DiscoveredServer {
                source,
                slug: normalize_slug(name),
                url,
                command,
                args,
            }
        })
        .collect()
}

pub fn normalize_slug(raw: &str) -> String {
    let cleaned: String = raw
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    cleaned.trim_matches('-').to_owned()
}
