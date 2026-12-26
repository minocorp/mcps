use std::{fs, path::Path};

use toml_edit::{DocumentMut, InlineTable, Item, Table, value};

use crate::{
    AgentTarget, ConnectOptions, ConnectOutcome, DiscoveredServer, Result,
    atomic_write_with_backup, normalize_slug,
};

pub fn config_path(home: &Path) -> std::path::PathBuf {
    home.join(".codex/config.toml")
}

pub fn discover(home: &Path) -> Result<Vec<DiscoveredServer>> {
    let path = config_path(home);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let raw = fs::read_to_string(&path)?;
    let doc: DocumentMut = raw.parse()?;
    let Some(servers) = doc.get("mcp_servers").and_then(Item::as_table) else {
        return Ok(Vec::new());
    };

    let mut out = Vec::new();
    for (name, item) in servers {
        if name == "mcps" {
            continue;
        }
        let Some(tbl) = item.as_table() else {
            continue;
        };
        let url = tbl.get("url").and_then(Item::as_str).map(ToOwned::to_owned);
        let command = tbl
            .get("command")
            .and_then(Item::as_str)
            .map(ToOwned::to_owned);
        let args = tbl
            .get("args")
            .and_then(Item::as_array)
            .map_or_default(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(ToOwned::to_owned))
                    .collect()
            });
        out.push(DiscoveredServer {
            source: AgentTarget::Codex,
            slug: normalize_slug(name),
            url,
            command,
            args,
        });
    }
    Ok(out)
}

pub fn connect(home: &Path, opts: &ConnectOptions) -> Result<ConnectOutcome> {
    let path = config_path(home);
    let raw = if path.exists() {
        fs::read_to_string(&path)?
    } else {
        String::new()
    };
    let mut doc: DocumentMut = raw.parse()?;
    if doc.get("mcp_servers").is_none() {
        let mut tbl = Table::new();
        tbl.set_implicit(true);
        doc.insert("mcp_servers", Item::Table(tbl));
    }

    if let Some(servers) = doc.get_mut("mcp_servers").and_then(Item::as_table_mut) {
        for name in &opts.clean_names {
            servers.remove(name);
        }
        let mut entry = Table::new();
        entry.insert("url", value(opts.mcp_url.as_str()));
        if let Some(tok) = &opts.bearer_token {
            let mut headers = InlineTable::new();
            headers.insert("Authorization", format!("Bearer {tok}").into());
            entry.insert("http_headers", value(headers));
        }
        servers.insert("mcps", Item::Table(entry));
    }

    let rendered = doc.to_string();
    let backup = atomic_write_with_backup(home, &path, &rendered, opts.dry_run)?;
    Ok(ConnectOutcome {
        target: AgentTarget::Codex,
        path,
        changed: true,
        backup_path: backup,
        preview: rendered,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_existing_codex_toml_comments() {
        let tmp = std::env::temp_dir().join(format!("mcps-codex-test-{}", std::process::id()));
        let codex_dir = tmp.join(".codex");
        fs::create_dir_all(&codex_dir).unwrap();
        let cfg = codex_dir.join("config.toml");
        fs::write(&cfg, "# my codex config\nmodel = \"gpt-5\"\n").unwrap();

        let outcome = connect(
            &tmp,
            &ConnectOptions {
                mcp_url: "https://mcps.minocorp.io/mcp".to_owned(),
                bearer_token: None,
                dry_run: false,
                clean_names: vec![],
                install_pi_skill: false,
            },
        )
        .unwrap();

        assert!(outcome.preview.contains("# my codex config"));
        assert!(outcome.preview.contains("https://mcps.minocorp.io/mcp"));
        fs::remove_dir_all(&tmp).ok();
    }
}
