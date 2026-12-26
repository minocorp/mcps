use std::io::{self, Write};

use anyhow::{Context, Result};
use mcps_connect::{
    AgentTarget, ConnectOptions, connect_target, detect_installed, discover_all, home_dir,
};
use serde_json::{Value, json};

pub(crate) fn run_connect(
    mcp_url: &str,
    only: Option<&str>,
    token: Option<String>,
    dry_run: bool,
    clean: bool,
    pi_skill: bool,
) -> Result<()> {
    let home = home_dir()?;
    let targets = match only {
        Some(raw) => raw
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(AgentTarget::parse)
            .collect::<std::result::Result<Vec<_>, _>>()?,
        None => detect_installed(&home),
    };

    let clean_names = if clean {
        discover_all(&home)?.into_iter().map(|d| d.slug).collect()
    } else {
        Vec::new()
    };

    let opts = ConnectOptions {
        mcp_url: mcp_url.to_owned(),
        bearer_token: token,
        dry_run,
        clean_names,
        install_pi_skill: pi_skill,
    };

    let mut out = io::stdout();
    for target in targets {
        let outcome = connect_target(target, &home, &opts)?;
        if dry_run {
            writeln!(
                out,
                "[dry-run] {} -> {}\n{}",
                outcome.target.as_str(),
                outcome.path.display(),
                outcome.preview
            )?;
        } else {
            writeln!(
                out,
                "connected {} -> {}",
                outcome.target.as_str(),
                outcome.path.display()
            )?;
        }
    }
    Ok(())
}

pub(crate) async fn run_import(server_url: &str, token: Option<&str>, dry_run: bool) -> Result<()> {
    let home = home_dir()?;
    let discovered = discover_all(&home)?;
    let mut seen = std::collections::HashSet::new();
    let mut unique = Vec::new();
    for srv in discovered {
        if seen.insert(srv.slug.clone()) {
            unique.push(srv);
        }
    }

    let mut out = io::stdout();
    if dry_run {
        for srv in &unique {
            writeln!(
                out,
                "[dry-run] import {} ({}) from {}",
                srv.slug,
                srv.url
                    .as_deref()
                    .or(srv.command.as_deref())
                    .unwrap_or("unknown"),
                srv.source.as_str()
            )?;
        }
        return Ok(());
    }

    let http = reqwest::Client::new();
    let endpoint = format!("{}/api/v1/servers", server_url.trim_end_matches('/'));
    for srv in unique {
        let transport = if srv.url.is_some() { "http" } else { "stdio" };
        let body = json!({
            "slug": srv.slug,
            "display_name": srv.slug,
            "transport": transport,
            "url": srv.url,
            "command": srv.command,
            "args": srv.args,
        });
        let mut req = http.post(&endpoint).json(&body);
        if let Some(tok) = token {
            req = req.bearer_auth(tok);
        }
        let resp = req.send().await.context("failed to reach mcps server")?;
        writeln!(out, "import {} -> {}", srv.slug, resp.status())?;
    }
    Ok(())
}

pub(crate) async fn run_tools(mcp_url: &str, token: &str, query: Option<&str>) -> Result<()> {
    let http = reqwest::Client::new();
    let res = mcp_rpc(&http, mcp_url, token, "tools/list", json!({})).await?;
    let q = query.map(str::to_ascii_lowercase);
    let mut out = io::stdout();

    if let Some(tools) = res.get("tools").and_then(Value::as_array) {
        for tool in tools {
            let name = tool.get("name").and_then(Value::as_str).unwrap_or("");
            let desc = tool
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("");
            if let Some(needle) = &q
                && !name.to_ascii_lowercase().contains(needle)
                && !desc.to_ascii_lowercase().contains(needle)
            {
                continue;
            }
            writeln!(out, "{name}\t{desc}")?;
        }
    }
    Ok(())
}

pub(crate) async fn run_call(
    mcp_url: &str,
    token: &str,
    server: &str,
    tool: &str,
    raw_args: Option<&str>,
) -> Result<()> {
    let args: Value = match raw_args {
        Some(s) => serde_json::from_str(s).context("invalid json arguments")?,
        None => json!({}),
    };
    let http = reqwest::Client::new();
    let full_name = format!("{server}__{tool}");
    let res = mcp_rpc(
        &http,
        mcp_url,
        token,
        "tools/call",
        json!({ "name": full_name, "arguments": args }),
    )
    .await?;
    let mut out = io::stdout();
    writeln!(out, "{}", serde_json::to_string_pretty(&res)?)?;
    Ok(())
}

async fn mcp_rpc(
    http: &reqwest::Client,
    mcp_url: &str,
    token: &str,
    method: &str,
    params: Value,
) -> Result<Value> {
    let resp = http
        .post(mcp_url)
        .bearer_auth(token)
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": method,
            "params": params,
        }))
        .send()
        .await?;
    let val: Value = resp.json().await?;
    if let Some(err) = val.get("error") {
        anyhow::bail!("mcp error: {err}");
    }
    Ok(val.get("result").cloned().unwrap_or(Value::Null))
}
