use std::path::Path;

use serde_json::{Map, Value, json};

use crate::{
    AgentTarget, ConnectOptions, ConnectOutcome, DiscoveredServer, Result,
    atomic_write_with_backup, discover_from_mcp_servers_map, parse_json_or_empty,
};

pub fn config_path(home: &Path) -> std::path::PathBuf {
    home.join(".pi/agent/mcp.json")
}

pub fn skill_path(home: &Path) -> std::path::PathBuf {
    home.join(".agents/skills/mcps/SKILL.md")
}

pub fn discover(home: &Path) -> Result<Vec<DiscoveredServer>> {
    let path = config_path(home);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let root = parse_json_or_empty(&path)?;
    Ok(discover_from_mcp_servers_map(
        AgentTarget::Pi,
        &root,
        "mcpServers",
    ))
}

pub fn connect(home: &Path, opts: &ConnectOptions) -> Result<ConnectOutcome> {
    let path = config_path(home);
    let mut root = parse_json_or_empty(&path)?;
    let obj = root
        .as_object_mut()
        .ok_or_else(|| std::io::Error::other("invalid json object"))?;
    let servers = obj
        .entry("mcpServers".to_owned())
        .or_insert_with(|| Value::Object(Map::new()));
    let map = servers
        .as_object_mut()
        .ok_or_else(|| std::io::Error::other("mcpServers is not an object"))?;

    for name in &opts.clean_names {
        map.remove(name);
    }

    let mut entry = Map::new();
    entry.insert("url".to_owned(), json!(opts.mcp_url));
    if let Some(tok) = &opts.bearer_token {
        entry.insert(
            "headers".to_owned(),
            json!({ "Authorization": format!("Bearer {tok}") }),
        );
    }
    map.insert("mcps".to_owned(), Value::Object(entry));

    let rendered = format!("{}\n", serde_json::to_string_pretty(&root)?);
    let backup = atomic_write_with_backup(home, &path, &rendered, opts.dry_run)?;

    if opts.install_pi_skill {
        let skill_md = format!(
            "---\nname: mcps\ndescription: Call MCP tools through the mcps CLI hub.\n---\n\nUse `mcps tools [query]` to inspect available tools and `mcps call <server> <tool> '<json>'` to invoke them against `{}`.\n",
            opts.mcp_url
        );
        let _ = atomic_write_with_backup(home, &skill_path(home), &skill_md, opts.dry_run)?;
    }

    Ok(ConnectOutcome {
        target: AgentTarget::Pi,
        path,
        changed: true,
        backup_path: backup,
        preview: rendered,
    })
}
