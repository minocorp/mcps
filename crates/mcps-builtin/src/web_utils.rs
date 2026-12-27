use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use url::Url;

use crate::{BuiltinContext, BuiltinError, Result, json_result, text_result, tool_def};

const MAX_FETCH_BYTES: usize = 512 * 1024;

pub async fn dispatch(
    kind: &str,
    ctx: &BuiltinContext<'_>,
    method: &str,
    params: Value,
) -> Result<Value> {
    match method {
        "tools/list" => Ok(json!({ "tools": list_tools(kind) })),
        "tools/call" => {
            let name = params
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| BuiltinError::BadRequest("missing tool name".to_owned()))?;
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            call_tool(kind, name, &args, ctx).await
        }
        other => Err(BuiltinError::BadRequest(format!(
            "unsupported method: {other}"
        ))),
    }
}

fn list_tools(kind: &str) -> Vec<Value> {
    match kind {
        "web_fetch" => vec![
            tool_def(
                "fetch_url",
                "Fetch a public web page over HTTP/HTTPS and return clean readable text.",
                &json!({
                    "type": "object",
                    "properties": {
                        "url": { "type": "string", "description": "HTTP or HTTPS URL to fetch" },
                        "max_chars": { "type": "integer", "description": "Maximum characters to return (default 20000)" }
                    },
                    "required": ["url"]
                }),
                true,
                false,
            ),
            tool_def(
                "fetch_json",
                "Fetch a JSON document from a public HTTP/HTTPS endpoint.",
                &json!({
                    "type": "object",
                    "properties": {
                        "url": { "type": "string", "description": "HTTP or HTTPS JSON URL" }
                    },
                    "required": ["url"]
                }),
                true,
                false,
            ),
            tool_def(
                "extract_links",
                "Fetch an HTML page and extract its title and hyperlinks.",
                &json!({
                    "type": "object",
                    "properties": {
                        "url": { "type": "string", "description": "Page URL" },
                        "limit": { "type": "integer", "description": "Max links to return (default 50)" }
                    },
                    "required": ["url"]
                }),
                true,
                false,
            ),
        ],
        "rss" => vec![tool_def(
            "fetch_feed",
            "Fetch and parse an RSS 2.0 or Atom feed into structured entries.",
            &json!({
                "type": "object",
                "properties": {
                    "url": { "type": "string", "description": "RSS or Atom feed URL" },
                    "limit": { "type": "integer", "description": "Maximum entries to return (default 25)" }
                },
                "required": ["url"]
            }),
            true,
            false,
        )],
        "dns_net" => vec![
            tool_def(
                "dns_lookup",
                "Resolve DNS records (A, AAAA, CNAME, MX, TXT, NS) via DNS-over-HTTPS.",
                &json!({
                    "type": "object",
                    "properties": {
                        "name": { "type": "string", "description": "Domain name" },
                        "record_type": { "type": "string", "description": "DNS record type (default A)" }
                    },
                    "required": ["name"]
                }),
                true,
                false,
            ),
            tool_def(
                "rdap_lookup",
                "Query RDAP domain registration information.",
                &json!({
                    "type": "object",
                    "properties": {
                        "domain": { "type": "string", "description": "Domain name (e.g. example.com)" }
                    },
                    "required": ["domain"]
                }),
                true,
                false,
            ),
            tool_def(
                "http_head",
                "Inspect HTTP status code and response headers for a URL.",
                &json!({
                    "type": "object",
                    "properties": {
                        "url": { "type": "string", "description": "Target URL" }
                    },
                    "required": ["url"]
                }),
                true,
                false,
            ),
        ],
        "time_utils" => vec![
            tool_def(
                "current_time",
                "Return the current UTC time in RFC 3339, Unix seconds, and optional fixed UTC offset.",
                &json!({
                    "type": "object",
                    "properties": {
                        "offset_hours": { "type": "integer", "description": "UTC offset in hours (e.g. 9 for KST, -5 for EST)" }
                    }
                }),
                true,
                false,
            ),
            tool_def(
                "convert_timestamp",
                "Convert between Unix epoch seconds and RFC 3339 timestamps.",
                &json!({
                    "type": "object",
                    "properties": {
                        "unix_seconds": { "type": "integer" },
                        "rfc3339": { "type": "string" }
                    }
                }),
                true,
                false,
            ),
        ],
        _ => Vec::new(),
    }
}

async fn call_tool(
    kind: &str,
    name: &str,
    args: &Value,
    ctx: &BuiltinContext<'_>,
) -> Result<Value> {
    match (kind, name) {
        ("web_fetch", "fetch_url") => {
            let raw_url = require_str(args, "url")?;
            validate_public_url(raw_url)?;
            let max_chars = args
                .get("max_chars")
                .and_then(Value::as_u64)
                .and_then(|v| usize::try_from(v).ok())
                .unwrap_or(20_000)
                .clamp(500, 100_000);
            let resp = ctx
                .http
                .get(raw_url)
                .header(http::header::USER_AGENT, "mcps-fetch/0.1")
                .send()
                .await?;
            let status = resp.status().as_u16();
            let content_type = resp
                .headers()
                .get(http::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_owned();
            let bytes = resp.bytes().await?;
            let body_slice = bytes
                .get(..MAX_FETCH_BYTES.min(bytes.len()))
                .unwrap_or(&bytes);
            let raw = String::from_utf8_lossy(body_slice);
            let cleaned = if content_type.contains("html") {
                strip_html(&raw)
            } else {
                raw.into_owned()
            };
            let out: String = cleaned.chars().take(max_chars).collect();
            Ok(json_result(&json!({
                "url": raw_url,
                "status": status,
                "content_type": content_type,
                "text": out
            })))
        }
        ("web_fetch", "fetch_json") => {
            let raw_url = require_str(args, "url")?;
            validate_public_url(raw_url)?;
            let resp = ctx
                .http
                .get(raw_url)
                .header(http::header::ACCEPT, "application/json")
                .send()
                .await?;
            let status = resp.status();
            let text = resp.text().await?;
            if !status.is_success() {
                return Ok(text_result(
                    &format!("HTTP {}: {}", status.as_u16(), text),
                    true,
                ));
            }
            let parsed: Value = serde_json::from_str(&text)?;
            Ok(json_result(&parsed))
        }
        ("web_fetch", "extract_links") => {
            let raw_url = require_str(args, "url")?;
            validate_public_url(raw_url)?;
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .and_then(|v| usize::try_from(v).ok())
                .unwrap_or(50)
                .min(200);
            let html = ctx.http.get(raw_url).send().await?.text().await?;
            let title = extract_tag_inner(&html, "title");
            let links = extract_hrefs(&html, raw_url, limit);
            Ok(json_result(&json!({
                "url": raw_url,
                "title": title,
                "links": links
            })))
        }
        ("rss", "fetch_feed") => {
            let raw_url = require_str(args, "url")?;
            validate_public_url(raw_url)?;
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .and_then(|v| usize::try_from(v).ok())
                .unwrap_or(25)
                .min(100);
            let xml = ctx
                .http
                .get(raw_url)
                .header(http::header::USER_AGENT, "mcps-rss/0.1")
                .send()
                .await?
                .text()
                .await?;
            let feed = parse_rss_or_atom(&xml, limit);
            Ok(json_result(&feed))
        }
        ("dns_net", "dns_lookup") => {
            let name = require_str(args, "name")?;
            let rtype = args
                .get("record_type")
                .and_then(Value::as_str)
                .unwrap_or("A");
            let url = Url::parse_with_params(
                "https://cloudflare-dns.com/dns-query",
                &[("name", name), ("type", rtype)],
            )?;
            let val: Value = ctx
                .http
                .get(url)
                .header(http::header::ACCEPT, "application/dns-json")
                .send()
                .await?
                .json()
                .await?;
            Ok(json_result(&val))
        }
        ("dns_net", "rdap_lookup") => {
            let domain = require_str(args, "domain")?;
            let url = format!("https://rdap.org/domain/{domain}");
            let val: Value = ctx
                .http
                .get(url)
                .header(http::header::ACCEPT, "application/rdap+json")
                .send()
                .await?
                .json()
                .await?;
            Ok(json_result(&val))
        }
        ("dns_net", "http_head") => {
            let raw_url = require_str(args, "url")?;
            validate_public_url(raw_url)?;
            let resp = ctx.http.head(raw_url).send().await?;
            let mut headers = serde_json::Map::new();
            for (k, v) in resp.headers() {
                if let Ok(s) = v.to_str() {
                    headers.insert(k.to_string(), Value::String(s.to_owned()));
                }
            }
            Ok(json_result(&json!({
                "url": raw_url,
                "status": resp.status().as_u16(),
                "headers": headers
            })))
        }
        ("time_utils", "current_time") => {
            let now = Utc::now();
            let offset_hours = args
                .get("offset_hours")
                .and_then(Value::as_i64)
                .and_then(|h| i32::try_from(h).ok())
                .unwrap_or(0)
                .clamp(-12, 14);
            let local = chrono::FixedOffset::east_opt(offset_hours * 3600)
                .map(|off| now.with_timezone(&off).to_rfc3339());
            Ok(json_result(&json!({
                "utc": now.to_rfc3339(),
                "unix_seconds": now.timestamp(),
                "offset_hours": offset_hours,
                "local": local
            })))
        }
        ("time_utils", "convert_timestamp") => {
            if let Some(secs) = args.get("unix_seconds").and_then(Value::as_i64) {
                let dt = DateTime::<Utc>::from_timestamp(secs, 0)
                    .ok_or_else(|| BuiltinError::BadRequest("invalid unix timestamp".to_owned()))?;
                Ok(json_result(&json!({
                    "unix_seconds": secs,
                    "utc": dt.to_rfc3339()
                })))
            } else if let Some(raw) = args.get("rfc3339").and_then(Value::as_str) {
                let dt = DateTime::parse_from_rfc3339(raw)
                    .map_err(|e| BuiltinError::BadRequest(format!("invalid rfc3339: {e}")))?;
                Ok(json_result(&json!({
                    "rfc3339": raw,
                    "utc": dt.with_timezone(&Utc).to_rfc3339(),
                    "unix_seconds": dt.timestamp()
                })))
            } else {
                Err(BuiltinError::BadRequest(
                    "provide either unix_seconds or rfc3339".to_owned(),
                ))
            }
        }
        _ => Err(BuiltinError::UnknownTool(name.to_owned())),
    }
}

fn require_str<'a>(args: &'a Value, key: &str) -> Result<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| BuiltinError::BadRequest(format!("missing required string '{key}'")))
}

fn validate_public_url(raw: &str) -> Result<()> {
    let parsed = Url::parse(raw)?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err(BuiltinError::BadRequest(
            "only http and https URLs are allowed".to_owned(),
        ));
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| BuiltinError::BadRequest("missing URL host".to_owned()))?;
    let lower = host.to_ascii_lowercase();
    let is_local_tld = lower
        .rsplit('.')
        .next()
        .is_some_and(|tld| tld == "local" || tld == "internal");
    if lower == "localhost"
        || is_local_tld
        || lower == "169.254.169.254"
        || lower == "127.0.0.1"
        || lower == "::1"
    {
        return Err(BuiltinError::BadRequest(
            "loopback and link-local hosts are not allowed".to_owned(),
        ));
    }
    Ok(())
}

fn strip_html(html: &str) -> String {
    let mut out = String::with_capacity(html.len() / 2);
    let mut in_tag = false;
    let mut skip_block: Option<&str> = None;
    let lower = html.to_ascii_lowercase();
    let bytes = html.as_bytes();
    let lower_bytes = lower.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        if let Some(end_tag) = skip_block {
            if lower_bytes
                .get(i..)
                .is_some_and(|s| s.starts_with(end_tag.as_bytes()))
            {
                i += end_tag.len();
                skip_block = None;
                continue;
            }
            i += 1;
            continue;
        }
        if bytes.get(i) == Some(&b'<') {
            if lower_bytes
                .get(i..)
                .is_some_and(|s| s.starts_with(b"<script"))
            {
                skip_block = Some("</script>");
                i += 7;
                continue;
            }
            if lower_bytes
                .get(i..)
                .is_some_and(|s| s.starts_with(b"<style"))
            {
                skip_block = Some("</style>");
                i += 6;
                continue;
            }
            in_tag = true;
            out.push(' ');
            i += 1;
            continue;
        }
        if bytes.get(i) == Some(&b'>') {
            in_tag = false;
            i += 1;
            continue;
        }
        if !in_tag && let Some(ch) = html.get(i..).and_then(|s| s.chars().next()) {
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        i += 1;
    }

    let decoded = decode_basic_entities(&out);
    let mut collapsed = String::with_capacity(decoded.len());
    let mut prev_ws = false;
    for ch in decoded.chars() {
        if ch.is_whitespace() {
            if !prev_ws {
                collapsed.push(' ');
                prev_ws = true;
            }
        } else {
            collapsed.push(ch);
            prev_ws = false;
        }
    }
    collapsed.trim().to_owned()
}

fn decode_basic_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
}

fn extract_tag_inner(doc: &str, tag: &str) -> Option<String> {
    let lower = doc.to_ascii_lowercase();
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let start = lower.find(&open)?;
    let after_open = doc.get(start..)?.find('>')?;
    let content_start = start + after_open + 1;
    let rel_end = lower.get(content_start..)?.find(&close)?;
    let raw = doc.get(content_start..content_start + rel_end)?;
    let cleaned = raw
        .trim()
        .strip_prefix("<![CDATA[")
        .and_then(|s| s.strip_suffix("]]>"))
        .unwrap_or(raw.trim());
    Some(decode_basic_entities(cleaned))
}

fn extract_hrefs(html: &str, base_url: &str, limit: usize) -> Vec<String> {
    let base = Url::parse(base_url).ok();
    let mut links = Vec::new();
    let mut rest = html;
    while links.len() < limit {
        let Some(pos) = rest.to_ascii_lowercase().find("href=") else {
            break;
        };
        let Some(after) = rest.get(pos + 5..) else {
            break;
        };
        let mut chars = after.chars();
        let Some(quote) = chars.next() else {
            break;
        };
        if quote != '"' && quote != '\'' {
            rest = after;
            continue;
        }
        let body = chars.as_str();
        let Some(end) = body.find(quote) else {
            break;
        };
        if let Some(raw_href) = body.get(..end) {
            let trimmed = raw_href.trim();
            if !trimmed.is_empty()
                && !trimmed.starts_with('#')
                && !trimmed.starts_with("javascript:")
            {
                let resolved = base
                    .as_ref()
                    .and_then(|b| b.join(trimmed).ok())
                    .map_or_else(|| trimmed.to_owned(), |u| u.to_string());
                if !links.contains(&resolved) {
                    links.push(resolved);
                }
            }
        }
        rest = body.get(end + 1..).unwrap_or("");
    }
    links
}

fn parse_rss_or_atom(xml: &str, limit: usize) -> Value {
    let title = extract_tag_inner(xml, "title").unwrap_or_default();
    let mut entries = Vec::new();
    let is_atom = xml.contains("<entry") && !xml.contains("<item");
    let block_tag = if is_atom { "entry" } else { "item" };
    let open_pat = format!("<{block_tag}");
    let close_pat = format!("</{block_tag}>");

    let mut rest = xml;
    while entries.len() < limit {
        let Some(start) = rest.find(&open_pat) else {
            break;
        };
        let Some(slice) = rest.get(start..) else {
            break;
        };
        let Some(end) = slice.find(&close_pat) else {
            break;
        };
        let Some(block) = slice.get(..end + close_pat.len()) else {
            break;
        };
        let item_title = extract_tag_inner(block, "title").unwrap_or_default();
        let item_link = extract_tag_inner(block, "link")
            .or_else(|| {
                extract_hrefs(block, "https://example.com", 1)
                    .into_iter()
                    .next()
            })
            .unwrap_or_default();
        let item_date = extract_tag_inner(block, "pubDate")
            .or_else(|| extract_tag_inner(block, "published"))
            .or_else(|| extract_tag_inner(block, "updated"))
            .unwrap_or_default();
        let item_summary = extract_tag_inner(block, "description")
            .or_else(|| extract_tag_inner(block, "summary"))
            .map_or_default(|s| strip_html(&s).chars().take(400).collect::<String>());

        entries.push(json!({
            "title": item_title,
            "link": item_link,
            "published": item_date,
            "summary": item_summary
        }));
        rest = slice.get(end + close_pat.len()..).unwrap_or("");
    }

    json!({
        "feed_title": title,
        "format": if is_atom { "atom" } else { "rss" },
        "entries": entries
    })
}
