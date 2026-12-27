use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, LazyLock},
    time::{Duration, Instant},
};

use axum::{
    Json,
    extract::{Query, State},
    response::IntoResponse,
};
use mcps_core::types::{AuthScope, AuthType, validate_slug};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::sync::RwLock;
use url::Url;

use crate::http::{AppState, auth::AuthUser};

const CURATED_JSON: &str = include_str!("directory.json");
const REGISTRY_ENDPOINT: &str = "https://registry.modelcontextprotocol.io/v0.1/servers";
const CACHE_TTL: Duration = Duration::from_secs(300);
const CACHE_MAX_ENTRIES: usize = 128;
const MAX_REGISTRY_BYTES: usize = 1_048_576;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "json dto matching directory schema"
)]
pub(crate) struct CuratedServer {
    pub(crate) slug: String,
    pub(crate) name: String,
    pub(crate) category: String,
    pub(crate) url: String,
    pub(crate) auth_type: AuthType,
    pub(crate) auth_scope: AuthScope,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) header_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) header_prefix: Option<String>,
    pub(crate) description: String,
    pub(crate) homepage: String,
    pub(crate) brand_color: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) brand_color_dark: Option<String>,
    #[serde(default)]
    pub(crate) brand_mono: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) icon: Option<String>,
    #[serde(default)]
    pub(crate) featured: bool,
    #[serde(default)]
    pub(crate) oauth_manual_client: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) oauth_app_url: Option<String>,
    #[serde(default)]
    pub(crate) oauth_env_configured: bool,
    #[serde(default)]
    pub(crate) tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct CategoryDef {
    pub(crate) id: &'static str,
    pub(crate) label: &'static str,
}

const CATEGORIES: &[CategoryDef] = &[
    CategoryDef {
        id: "engineering",
        label: "Engineering",
    },
    CategoryDef {
        id: "cloud",
        label: "Cloud & Infra",
    },
    CategoryDef {
        id: "data",
        label: "Data & DB",
    },
    CategoryDef {
        id: "productivity",
        label: "Productivity",
    },
    CategoryDef {
        id: "design",
        label: "Design & Media",
    },
    CategoryDef {
        id: "payments",
        label: "Payments & Ops",
    },
    CategoryDef {
        id: "ai",
        label: "AI & Search",
    },
];

static CURATED_SERVERS: LazyLock<Vec<CuratedServer>> =
    LazyLock::new(|| serde_json::from_str(CURATED_JSON).unwrap_or_default());

static CURATED_URLS: LazyLock<HashSet<String>> = LazyLock::new(|| {
    CURATED_SERVERS
        .iter()
        .map(|s| normalize_url(&s.url))
        .collect()
});

#[derive(Debug, Clone, Serialize)]
pub(crate) struct RegistryServer {
    pub(crate) registry_name: String,
    pub(crate) slug: String,
    pub(crate) name: String,
    pub(crate) description: String,
    pub(crate) url: String,
    pub(crate) homepage: Option<String>,
    pub(crate) version: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
struct RegistrySearchPayload {
    servers: Vec<RegistryServer>,
    next_cursor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    warning: Option<String>,
}

#[derive(Clone)]
struct CacheEntry {
    inserted_at: Instant,
    payload: RegistrySearchPayload,
}

#[derive(Clone)]
pub(crate) struct DirectoryState {
    client: reqwest::Client,
    cache: Arc<RwLock<HashMap<String, CacheEntry>>>,
}

impl DirectoryState {
    pub(crate) fn new() -> anyhow::Result<Self> {
        let client = reqwest::Client::builder()
            .user_agent(format!("mcps/{}", env!("CARGO_PKG_VERSION")))
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(5))
            .build()?;
        Ok(Self {
            client,
            cache: Arc::new(RwLock::new(HashMap::new())),
        })
    }
}

pub(crate) async fn get_directory(AuthUser(_user): AuthUser) -> impl IntoResponse {
    let servers: Vec<CuratedServer> = CURATED_SERVERS
        .iter()
        .cloned()
        .map(|mut item| {
            item.oauth_env_configured = mcps_auth::upstream::is_env_oauth_configured(&item.slug);
            item
        })
        .collect();
    Json(json!({
        "servers": servers,
        "categories": CATEGORIES,
    }))
}

#[derive(Debug, Deserialize)]
pub(crate) struct RegistryQuery {
    pub(crate) q: Option<String>,
    pub(crate) cursor: Option<String>,
}

pub(crate) async fn search_registry(
    State(state): State<AppState>,
    AuthUser(_user): AuthUser,
    Query(query): Query<RegistryQuery>,
) -> impl IntoResponse {
    let q = query.q.unwrap_or_default().trim().to_owned();
    if q.chars().count() < 2 {
        return Json(RegistrySearchPayload {
            servers: Vec::new(),
            next_cursor: None,
            warning: None,
        });
    }

    let cursor = query
        .cursor
        .map(|c| c.trim().to_owned())
        .filter(|c| !c.is_empty());
    let cache_key = format!(
        "{}::{}",
        q.to_ascii_lowercase(),
        cursor.as_deref().unwrap_or("")
    );

    if let Some(hit) = read_cache(&state.directory, &cache_key).await {
        return Json(hit);
    }

    let payload = fetch_registry(&state.directory.client, &q, cursor.as_deref()).await;
    if payload.warning.is_none() {
        write_cache(&state.directory, cache_key, payload.clone()).await;
    }

    Json(payload)
}

async fn read_cache(dir: &DirectoryState, key: &str) -> Option<RegistrySearchPayload> {
    let guard = dir.cache.read().await;
    let entry = guard.get(key)?;
    if entry.inserted_at.elapsed() < CACHE_TTL {
        Some(entry.payload.clone())
    } else {
        None
    }
}

async fn write_cache(dir: &DirectoryState, key: String, payload: RegistrySearchPayload) {
    let mut guard = dir.cache.write().await;
    guard.retain(|_, v| v.inserted_at.elapsed() < CACHE_TTL);
    if guard.len() >= CACHE_MAX_ENTRIES
        && let Some(oldest) = guard
            .iter()
            .min_by_key(|(_, v)| v.inserted_at)
            .map(|(k, _)| k.clone())
    {
        guard.remove(&oldest);
    }
    guard.insert(
        key,
        CacheEntry {
            inserted_at: Instant::now(),
            payload,
        },
    );
}

#[derive(Debug, Deserialize)]
struct UpstreamRegistryResponse {
    #[serde(default)]
    servers: Vec<UpstreamRegistryWrapper>,
    #[serde(default)]
    metadata: Option<UpstreamMetadata>,
}

#[derive(Debug, Deserialize)]
struct UpstreamMetadata {
    #[serde(rename = "nextCursor")]
    next_cursor: Option<String>,
}

#[derive(Debug, Deserialize)]
struct UpstreamRegistryWrapper {
    server: UpstreamServer,
    #[serde(rename = "_meta", default)]
    meta: Option<UpstreamMeta>,
}

#[derive(Debug, Deserialize)]
struct UpstreamMeta {
    #[serde(rename = "io.modelcontextprotocol.registry/official")]
    official: Option<UpstreamOfficialMeta>,
}

#[derive(Debug, Deserialize)]
struct UpstreamOfficialMeta {
    #[serde(rename = "isLatest")]
    is_latest: Option<bool>,
    status: Option<String>,
}

#[derive(Debug, Deserialize)]
struct UpstreamServer {
    name: String,
    title: Option<String>,
    description: Option<String>,
    version: Option<String>,
    #[serde(rename = "websiteUrl")]
    website_url: Option<String>,
    #[serde(default)]
    remotes: Vec<UpstreamRemote>,
}

#[derive(Debug, Deserialize)]
struct UpstreamRemote {
    #[serde(rename = "type")]
    kind: Option<String>,
    url: Option<String>,
}

async fn fetch_registry(
    client: &reqwest::Client,
    q: &str,
    cursor: Option<&str>,
) -> RegistrySearchPayload {
    let mut params: Vec<(&str, &str)> = vec![("version", "latest"), ("limit", "30"), ("search", q)];
    if let Some(c) = cursor {
        params.push(("cursor", c));
    }

    let Ok(url) = Url::parse_with_params(REGISTRY_ENDPOINT, &params) else {
        return RegistrySearchPayload {
            servers: Vec::new(),
            next_cursor: None,
            warning: Some("Invalid registry query.".to_owned()),
        };
    };

    let Ok(resp) = client.get(url).send().await else {
        return RegistrySearchPayload {
            servers: Vec::new(),
            next_cursor: None,
            warning: Some("Official MCP Registry is temporarily unavailable.".to_owned()),
        };
    };

    if !resp.status().is_success() {
        return RegistrySearchPayload {
            servers: Vec::new(),
            next_cursor: None,
            warning: Some(format!(
                "Official MCP Registry returned HTTP {}.",
                resp.status().as_u16()
            )),
        };
    }

    let Ok(bytes) = resp.bytes().await else {
        return RegistrySearchPayload {
            servers: Vec::new(),
            next_cursor: None,
            warning: Some("Failed to read Official MCP Registry response.".to_owned()),
        };
    };

    if bytes.len() > MAX_REGISTRY_BYTES {
        return RegistrySearchPayload {
            servers: Vec::new(),
            next_cursor: None,
            warning: Some("Official MCP Registry response exceeded size limit.".to_owned()),
        };
    }

    let Ok(parsed) = serde_json::from_slice::<UpstreamRegistryResponse>(&bytes) else {
        return RegistrySearchPayload {
            servers: Vec::new(),
            next_cursor: None,
            warning: Some("Official MCP Registry returned unexpected JSON.".to_owned()),
        };
    };

    let mut seen_urls: HashSet<String> = HashSet::new();
    let mut results = Vec::new();

    for item in parsed.servers {
        if let Some(official) = item.meta.as_ref().and_then(|m| m.official.as_ref()) {
            if official.is_latest == Some(false) {
                continue;
            }
            if official.status.as_deref().is_some_and(|s| s != "active") {
                continue;
            }
        }

        let Some(remote_url) = pick_remote_url(&item.server.remotes) else {
            continue;
        };

        let norm = normalize_url(&remote_url);
        if CURATED_URLS.contains(&norm) || !seen_urls.insert(norm) {
            continue;
        }

        let slug = synthesize_slug(&item.server.name);
        let display = item
            .server
            .title
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| humanize_registry_name(&item.server.name));
        let description = item
            .server
            .description
            .map_or_default(|d| d.trim().to_owned());

        results.push(RegistryServer {
            registry_name: item.server.name,
            slug,
            name: display,
            description,
            url: remote_url,
            homepage: item
                .server
                .website_url
                .filter(|u| u.starts_with("https://")),
            version: item.server.version,
        });
    }

    RegistrySearchPayload {
        servers: results,
        next_cursor: parsed.metadata.and_then(|m| m.next_cursor),
        warning: None,
    }
}

fn pick_remote_url(remotes: &[UpstreamRemote]) -> Option<String> {
    let valid = |r: &UpstreamRemote| -> Option<String> {
        let raw = r.url.as_deref()?.trim();
        if raw.contains('{') || raw.contains('}') {
            return None;
        }
        let parsed = Url::parse(raw).ok()?;
        if parsed.scheme() != "https" || parsed.host_str().is_none() {
            return None;
        }
        Some(raw.to_owned())
    };

    for r in remotes {
        if r.kind.as_deref() == Some("streamable-http")
            && let Some(u) = valid(r)
        {
            return Some(u);
        }
    }
    for r in remotes {
        if let Some(u) = valid(r) {
            return Some(u);
        }
    }
    None
}

fn normalize_url(raw: &str) -> String {
    raw.trim().trim_end_matches('/').to_ascii_lowercase()
}

fn synthesize_slug(registry_name: &str) -> String {
    let parts: Vec<&str> = registry_name.split('/').collect();
    let candidate = match parts.as_slice() {
        [ns, name] => {
            let trimmed = name.trim();
            if trimmed.eq_ignore_ascii_case("mcp")
                || trimmed.eq_ignore_ascii_case("mcp-server")
                || trimmed.eq_ignore_ascii_case("server")
            {
                let vendor = ns.rsplit('.').next().unwrap_or(ns);
                vendor.to_owned()
            } else {
                trimmed.to_owned()
            }
        }
        _ => registry_name.to_owned(),
    };

    let mut slug = String::with_capacity(candidate.len());
    let mut prev_dash = false;
    for ch in candidate.chars() {
        let low = ch.to_ascii_lowercase();
        if low.is_ascii_alphanumeric() {
            slug.push(low);
            prev_dash = false;
        } else if !slug.is_empty() && !prev_dash {
            slug.push('-');
            prev_dash = true;
        }
        if slug.len() >= 60 {
            break;
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    if validate_slug(&slug).is_ok() {
        slug
    } else {
        "mcp-server".to_owned()
    }
}

fn humanize_registry_name(registry_name: &str) -> String {
    registry_name
        .rsplit('/')
        .next()
        .unwrap_or(registry_name)
        .replace(['-', '_'], " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curated_directory_json_is_valid() {
        let parsed: Vec<CuratedServer> =
            serde_json::from_str(CURATED_JSON).expect("curated directory json should parse");
        assert!(parsed.len() >= 150);

        let valid_categories: HashSet<&str> = CATEGORIES.iter().map(|c| c.id).collect();
        let mut slugs = HashSet::new();
        let mut urls = HashSet::new();

        for item in &parsed {
            assert!(
                validate_slug(&item.slug).is_ok(),
                "invalid slug: {}",
                item.slug
            );
            assert!(slugs.insert(item.slug.clone()), "dup slug: {}", item.slug);

            let parsed_url = Url::parse(&item.url).expect("valid url");
            assert_eq!(parsed_url.scheme(), "https");
            assert!(
                urls.insert(normalize_url(&item.url)),
                "dup url: {}",
                item.url
            );

            assert!(
                valid_categories.contains(item.category.as_str()),
                "unknown category: {}",
                item.category
            );
            assert_ne!(item.name.trim(), "");
            assert_ne!(item.description.trim(), "");
        }
    }

    #[test]
    fn slug_synthesis_produces_valid_slugs() {
        assert_eq!(synthesize_slug("app.linear/mcp"), "linear");
        assert_eq!(
            synthesize_slug("com.example/My_Cool.Server"),
            "my-cool-server"
        );
        assert_eq!(synthesize_slug("io.github.org/mcp-server"), "org");
        assert!(validate_slug(&synthesize_slug("///")).is_ok());
    }
}
