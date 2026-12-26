use std::path::Path;

use serde_json::{Map, Value, json};

use crate::{
    AgentTarget, ConnectOptions, ConnectOutcome, DiscoveredServer, Result,
    atomic_write_with_backup, discover_from_mcp_servers_map, parse_json_or_empty,
};

pub fn config_path(home: &Path) -> std::path::PathBuf {
    let jsonc = home.join(".config/opencode/opencode.jsonc");
    if jsonc.exists() {
        return jsonc;
    }
    home.join(".config/opencode/opencode.json")
}

pub fn discover(home: &Path) -> Result<Vec<DiscoveredServer>> {
    let path = config_path(home);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let root = parse_json_or_empty(&path)?;
    Ok(discover_from_mcp_servers_map(
        AgentTarget::Opencode,
        &root,
        "mcp",
    ))
}

pub fn connect(home: &Path, opts: &ConnectOptions) -> Result<ConnectOutcome> {
    let path = config_path(home);
    let mut root = parse_json_or_empty(&path)?;
    let obj = root
        .as_object_mut()
        .ok_or_else(|| std::io::Error::other("invalid json object"))?;
    let servers = obj
        .entry("mcp".to_owned())
        .or_insert_with(|| Value::Object(Map::new()));
    let map = servers
        .as_object_mut()
        .ok_or_else(|| std::io::Error::other("mcp is not an object"))?;

    for name in &opts.clean_names {
        map.remove(name);
    }

    let mut entry = Map::new();
    entry.insert("type".to_owned(), json!("remote"));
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
    Ok(ConnectOutcome {
        target: AgentTarget::Opencode,
        path,
        changed: true,
        backup_path: backup,
        preview: rendered,
    })
}
