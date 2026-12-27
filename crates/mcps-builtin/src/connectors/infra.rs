use serde_json::json;

use crate::rest::{AuthPlacement, BodyMode, RestConnectorSpec, RestTool, obj_schema};

pub const KINDS: &[&str] = &[
    "tailscale",
    "prometheus",
    "grafana",
    "argocd",
    "hetzner",
    "coolify",
    "home_assistant",
    "meilisearch",
    "qdrant",
    "plausible",
    "umami",
    "ntfy",
];

pub fn find(kind: &str) -> Option<RestConnectorSpec> {
    match kind {
        "tailscale" => Some(tailscale()),
        "prometheus" => Some(prometheus()),
        "grafana" => Some(grafana()),
        "argocd" => Some(argocd()),
        "hetzner" => Some(hetzner()),
        "coolify" => Some(coolify()),
        "home_assistant" => Some(home_assistant()),
        "meilisearch" => Some(meilisearch()),
        "qdrant" => Some(qdrant()),
        "plausible" => Some(plausible()),
        "umami" => Some(umami()),
        "ntfy" => Some(ntfy()),
        _ => None,
    }
}

fn tailscale() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "tailscale",
        default_base_url: "https://api.tailscale.com/api/v2",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "list_devices",
                "List all devices in a Tailscale tailnet.",
                "/tailnet/{tailnet}/devices",
            )
            .query(&["fields"])
            .schema(obj_schema(
                json!({
                    "tailnet": { "type": "string", "description": "Tailnet name or '-' for default" },
                    "fields": { "type": "string", "description": "Optional 'all' or 'default'" }
                }),
                &["tailnet"],
            )),
            RestTool::get(
                "get_device",
                "Get detailed status, IP addresses, and tags for a specific Tailscale device.",
                "/device/{device_id}",
            )
            .query(&["fields"])
            .schema(obj_schema(
                json!({
                    "device_id": { "type": "string" },
                    "fields": { "type": "string" }
                }),
                &["device_id"],
            )),
            RestTool::post(
                "authorize_device",
                "Authorize or deauthorize a Tailscale device.",
                "/device/{device_id}/authorized",
            )
            .schema(obj_schema(
                json!({
                    "device_id": { "type": "string" },
                    "authorized": { "type": "boolean" }
                }),
                &["device_id", "authorized"],
            )),
            RestTool::post(
                "set_device_tags",
                "Replace ACL tags assigned to a Tailscale device.",
                "/device/{device_id}/tags",
            )
            .schema(obj_schema(
                json!({
                    "device_id": { "type": "string" },
                    "tags": { "type": "array", "items": { "type": "string" } }
                }),
                &["device_id", "tags"],
            )),
            RestTool::get(
                "get_device_routes",
                "List advertised and enabled subnet routes for a device.",
                "/device/{device_id}/routes",
            )
            .schema(obj_schema(
                json!({ "device_id": { "type": "string" } }),
                &["device_id"],
            )),
            RestTool::post(
                "set_device_routes",
                "Enable subnet routes on a Tailscale device.",
                "/device/{device_id}/routes",
            )
            .schema(obj_schema(
                json!({
                    "device_id": { "type": "string" },
                    "routes": { "type": "array", "items": { "type": "string" } }
                }),
                &["device_id", "routes"],
            )),
            RestTool::delete(
                "delete_device",
                "Remove a device from the tailnet.",
                "/device/{device_id}",
            )
            .schema(obj_schema(
                json!({ "device_id": { "type": "string" } }),
                &["device_id"],
            )),
            RestTool::get(
                "get_acl",
                "Fetch the current Tailscale ACL / grants policy document.",
                "/tailnet/{tailnet}/acl",
            )
            .schema(obj_schema(
                json!({ "tailnet": { "type": "string", "description": "Tailnet name or '-'" } }),
                &["tailnet"],
            )),
            RestTool::get(
                "get_dns_nameservers",
                "List global DNS nameservers configured for the tailnet.",
                "/tailnet/{tailnet}/dns/nameservers",
            )
            .schema(obj_schema(
                json!({ "tailnet": { "type": "string" } }),
                &["tailnet"],
            )),
            RestTool::get(
                "get_dns_preferences",
                "Check MagicDNS and DNS preferences for the tailnet.",
                "/tailnet/{tailnet}/dns/preferences",
            )
            .schema(obj_schema(
                json!({ "tailnet": { "type": "string" } }),
                &["tailnet"],
            )),
            RestTool::get(
                "list_keys",
                "List auth keys and API keys in the tailnet.",
                "/tailnet/{tailnet}/keys",
            )
            .schema(obj_schema(
                json!({ "tailnet": { "type": "string" } }),
                &["tailnet"],
            )),
            RestTool::post(
                "create_auth_key",
                "Create a new Tailscale device auth key.",
                "/tailnet/{tailnet}/keys",
            )
            .schema(obj_schema(
                json!({
                    "tailnet": { "type": "string" },
                    "capabilities": { "type": "object" },
                    "expirySeconds": { "type": "integer" },
                    "description": { "type": "string" }
                }),
                &["tailnet", "capabilities"],
            )),
            RestTool::get(
                "list_users",
                "List users in the Tailscale tailnet.",
                "/tailnet/{tailnet}/users",
            )
            .schema(obj_schema(
                json!({ "tailnet": { "type": "string" } }),
                &["tailnet"],
            )),
        ],
    }
}

fn prometheus() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "prometheus",
        default_base_url: "",
        config_url_key: Some("base_url"),
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "instant_query",
                "Execute an instant PromQL query.",
                "/api/v1/query",
            )
            .query(&["query", "time"])
            .schema(obj_schema(
                json!({
                    "query": { "type": "string", "description": "PromQL expression" },
                    "time": { "type": "string", "description": "Optional RFC3339 or Unix timestamp" }
                }),
                &["query"],
            )),
            RestTool::get(
                "range_query",
                "Execute a PromQL range query over a time window.",
                "/api/v1/query_range",
            )
            .query(&["query", "start", "end", "step"])
            .schema(obj_schema(
                json!({
                    "query": { "type": "string" },
                    "start": { "type": "string" },
                    "end": { "type": "string" },
                    "step": { "type": "string", "description": "Step duration e.g. 60s" }
                }),
                &["query", "start", "end", "step"],
            )),
            RestTool::get(
                "list_metrics",
                "List all available metric names.",
                "/api/v1/label/__name__/values",
            ),
            RestTool::get("list_targets", "Inspect active Prometheus scrape targets.", "/api/v1/targets"),
            RestTool::get("list_alerts", "List currently firing and pending alerts.", "/api/v1/alerts"),
            RestTool::get("list_rules", "List alerting and recording rules.", "/api/v1/rules"),
        ],
    }
}

fn grafana() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "grafana",
        default_base_url: "",
        config_url_key: Some("base_url"),
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "search_dashboards",
                "Search Grafana dashboards and folders.",
                "/api/search",
            )
            .query(&["query", "tag", "type", "limit"])
            .schema(obj_schema(
                json!({
                    "query": { "type": "string" },
                    "tag": { "type": "string" },
                    "type": { "type": "string", "description": "dash-db or dash-folder" },
                    "limit": { "type": "integer" }
                }),
                &[],
            )),
            RestTool::get(
                "get_dashboard",
                "Get full Grafana dashboard JSON by UID.",
                "/api/dashboards/uid/{uid}",
            )
            .schema(obj_schema(json!({ "uid": { "type": "string" } }), &["uid"])),
            RestTool::get(
                "list_datasources",
                "List configured Grafana datasources.",
                "/api/datasources",
            ),
            RestTool::get(
                "list_alert_rules",
                "List Grafana Unified Alerting rules.",
                "/api/v1/provisioning/alert-rules",
            ),
            RestTool::get(
                "list_annotations",
                "Query Grafana annotations.",
                "/api/annotations",
            )
            .query(&["from", "to", "dashboardUID", "limit"])
            .schema(obj_schema(
                json!({
                    "from": { "type": "integer" },
                    "to": { "type": "integer" },
                    "dashboardUID": { "type": "string" },
                    "limit": { "type": "integer" }
                }),
                &[],
            )),
            RestTool::post(
                "create_annotation",
                "Create a Grafana annotation on a dashboard or globally.",
                "/api/annotations",
            )
            .schema(obj_schema(
                json!({
                    "text": { "type": "string" },
                    "tags": { "type": "array", "items": { "type": "string" } },
                    "dashboardUID": { "type": "string" }
                }),
                &["text"],
            )),
        ],
    }
}

fn argocd() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "argocd",
        default_base_url: "",
        config_url_key: Some("base_url"),
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "list_applications",
                "List Argo CD applications.",
                "/api/v1/applications",
            )
            .query(&["projects", "selector"])
            .schema(obj_schema(
                json!({
                    "projects": { "type": "string" },
                    "selector": { "type": "string" }
                }),
                &[],
            )),
            RestTool::get(
                "get_application",
                "Get detailed status and health of an Argo CD application.",
                "/api/v1/applications/{name}",
            )
            .schema(obj_schema(
                json!({ "name": { "type": "string" } }),
                &["name"],
            )),
            RestTool::post(
                "sync_application",
                "Trigger a sync on an Argo CD application.",
                "/api/v1/applications/{name}/sync",
            )
            .destructive()
            .schema(obj_schema(
                json!({
                    "name": { "type": "string" },
                    "revision": { "type": "string" },
                    "prune": { "type": "boolean" },
                    "dryRun": { "type": "boolean" }
                }),
                &["name"],
            )),
            RestTool::get(
                "get_resource_tree",
                "Inspect the Kubernetes resource tree for an Argo CD application.",
                "/api/v1/applications/{name}/resource-tree",
            )
            .schema(obj_schema(
                json!({ "name": { "type": "string" } }),
                &["name"],
            )),
            RestTool::get(
                "list_clusters",
                "List clusters registered in Argo CD.",
                "/api/v1/clusters",
            ),
            RestTool::get(
                "list_projects",
                "List Argo CD projects.",
                "/api/v1/projects",
            ),
        ],
    }
}

fn hetzner() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "hetzner",
        default_base_url: "https://api.hetzner.cloud/v1",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get("list_servers", "List Hetzner Cloud servers.", "/servers")
                .query(&["name", "label_selector", "status"])
                .schema(obj_schema(
                    json!({
                        "name": { "type": "string" },
                        "label_selector": { "type": "string" },
                        "status": { "type": "string" }
                    }),
                    &[],
                )),
            RestTool::get(
                "get_server",
                "Get details for a Hetzner server.",
                "/servers/{id}",
            )
            .schema(obj_schema(json!({ "id": { "type": "integer" } }), &["id"])),
            RestTool::post(
                "reboot_server",
                "Soft reboot a Hetzner Cloud server.",
                "/servers/{id}/actions/reboot",
            )
            .destructive()
            .schema(obj_schema(json!({ "id": { "type": "integer" } }), &["id"])),
            RestTool::get("list_volumes", "List Hetzner Cloud volumes.", "/volumes"),
            RestTool::get(
                "list_networks",
                "List Hetzner Cloud private networks.",
                "/networks",
            ),
            RestTool::get(
                "list_firewalls",
                "List Hetzner Cloud firewalls.",
                "/firewalls",
            ),
            RestTool::get(
                "list_load_balancers",
                "List Hetzner Cloud load balancers.",
                "/load_balancers",
            ),
        ],
    }
}

fn coolify() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "coolify",
        default_base_url: "",
        config_url_key: Some("base_url"),
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "list_applications",
                "List deployed Coolify applications.",
                "/api/v1/applications",
            ),
            RestTool::get(
                "get_application",
                "Get details of a Coolify application by UUID.",
                "/api/v1/applications/{uuid}",
            )
            .schema(obj_schema(
                json!({ "uuid": { "type": "string" } }),
                &["uuid"],
            )),
            RestTool::post(
                "deploy_application",
                "Trigger deployment for a Coolify application.",
                "/api/v1/deploy",
            )
            .query(&["uuid", "force"])
            .body(BodyMode::None)
            .schema(obj_schema(
                json!({
                    "uuid": { "type": "string" },
                    "force": { "type": "boolean" }
                }),
                &["uuid"],
            )),
            RestTool::get(
                "list_servers",
                "List Coolify managed servers.",
                "/api/v1/servers",
            ),
            RestTool::get(
                "list_databases",
                "List Coolify managed databases.",
                "/api/v1/databases",
            ),
            RestTool::get(
                "list_services",
                "List Coolify services.",
                "/api/v1/services",
            ),
            RestTool::get(
                "list_deployments",
                "List recent Coolify deployments.",
                "/api/v1/deployments",
            ),
        ],
    }
}

fn home_assistant() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "home_assistant",
        default_base_url: "",
        config_url_key: Some("base_url"),
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get("get_states", "List all Home Assistant entity states.", "/api/states"),
            RestTool::get(
                "get_state",
                "Get the current state and attributes of a Home Assistant entity.",
                "/api/states/{entity_id}",
            )
            .schema(obj_schema(
                json!({ "entity_id": { "type": "string", "description": "e.g. light.living_room" } }),
                &["entity_id"],
            )),
            RestTool::post(
                "call_service",
                "Call a Home Assistant service (e.g. light/turn_on, climate/set_temperature).",
                "/api/services/{domain}/{service}",
            )
            .schema(obj_schema(
                json!({
                    "domain": { "type": "string", "description": "e.g. light, switch, climate" },
                    "service": { "type": "string", "description": "e.g. turn_on, turn_off, toggle" },
                    "entity_id": { "type": "string" }
                }),
                &["domain", "service"],
            )),
            RestTool::get("list_services", "List all available Home Assistant domains and services.", "/api/services"),
            RestTool::get(
                "get_config",
                "Inspect Home Assistant instance configuration and location.",
                "/api/config",
            ),
        ],
    }
}

fn meilisearch() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "meilisearch",
        default_base_url: "",
        config_url_key: Some("base_url"),
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get("list_indexes", "List all Meilisearch indexes.", "/indexes"),
            RestTool::post(
                "search",
                "Search documents in a Meilisearch index.",
                "/indexes/{index_uid}/search",
            )
            .read_only()
            .schema(obj_schema(
                json!({
                    "index_uid": { "type": "string" },
                    "q": { "type": "string" },
                    "limit": { "type": "integer" },
                    "filter": { "type": "string" }
                }),
                &["index_uid", "q"],
            )),
            RestTool::get(
                "get_document",
                "Fetch a document by ID from a Meilisearch index.",
                "/indexes/{index_uid}/documents/{document_id}",
            )
            .schema(obj_schema(
                json!({
                    "index_uid": { "type": "string" },
                    "document_id": { "type": "string" }
                }),
                &["index_uid", "document_id"],
            )),
            RestTool::get(
                "get_stats",
                "Get global Meilisearch index statistics.",
                "/stats",
            ),
        ],
    }
}

fn qdrant() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "qdrant",
        default_base_url: "",
        config_url_key: Some("base_url"),
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "list_collections",
                "List all Qdrant vector collections.",
                "/collections",
            ),
            RestTool::get(
                "get_collection",
                "Inspect configuration and vector count for a Qdrant collection.",
                "/collections/{collection_name}",
            )
            .schema(obj_schema(
                json!({ "collection_name": { "type": "string" } }),
                &["collection_name"],
            )),
            RestTool::post(
                "scroll_points",
                "Scroll stored points and payloads in a Qdrant collection.",
                "/collections/{collection_name}/points/scroll",
            )
            .read_only()
            .schema(obj_schema(
                json!({
                    "collection_name": { "type": "string" },
                    "limit": { "type": "integer" },
                    "with_payload": { "type": "boolean" }
                }),
                &["collection_name"],
            )),
            RestTool::post(
                "query_points",
                "Run vector similarity search in a Qdrant collection.",
                "/collections/{collection_name}/points/query",
            )
            .read_only()
            .schema(obj_schema(
                json!({
                    "collection_name": { "type": "string" },
                    "query": { "type": "array", "items": { "type": "number" } },
                    "limit": { "type": "integer" },
                    "with_payload": { "type": "boolean" }
                }),
                &["collection_name", "query"],
            )),
        ],
    }
}

fn plausible() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "plausible",
        default_base_url: "https://plausible.io",
        config_url_key: Some("base_url"),
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::post(
                "query_stats",
                "Run a Plausible Analytics v2 stats query.",
                "/api/v2/query",
            )
            .read_only()
            .schema(obj_schema(
                json!({
                    "site_id": { "type": "string" },
                    "metrics": { "type": "array", "items": { "type": "string" } },
                    "date_range": { "type": "string", "description": "e.g. 7d, 30d, month" },
                    "dimensions": { "type": "array", "items": { "type": "string" } }
                }),
                &["site_id", "metrics", "date_range"],
            )),
            RestTool::get(
                "realtime_visitors",
                "Get current realtime visitors count for a Plausible site.",
                "/api/v1/stats/realtime/visitors",
            )
            .query(&["site_id"])
            .schema(obj_schema(
                json!({ "site_id": { "type": "string" } }),
                &["site_id"],
            )),
        ],
    }
}

fn umami() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "umami",
        default_base_url: "https://api.umami.is",
        config_url_key: Some("base_url"),
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "list_websites",
                "List websites tracked in Umami.",
                "/v1/websites",
            ),
            RestTool::get(
                "get_website_stats",
                "Get pageviews, visitors, and bounce stats for a website.",
                "/v1/websites/{website_id}/stats",
            )
            .query(&["startAt", "endAt"])
            .schema(obj_schema(
                json!({
                    "website_id": { "type": "string" },
                    "startAt": { "type": "integer", "description": "Start epoch ms" },
                    "endAt": { "type": "integer", "description": "End epoch ms" }
                }),
                &["website_id", "startAt", "endAt"],
            )),
            RestTool::get(
                "get_active_visitors",
                "Get active visitors on a website right now.",
                "/v1/websites/{website_id}/active",
            )
            .schema(obj_schema(
                json!({ "website_id": { "type": "string" } }),
                &["website_id"],
            )),
        ],
    }
}

fn ntfy() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "ntfy",
        default_base_url: "https://ntfy.sh",
        config_url_key: Some("base_url"),
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::post(
                "publish_notification",
                "Send a push notification to an ntfy topic.",
                "/",
            )
            .schema(obj_schema(
                json!({
                    "topic": { "type": "string" },
                    "title": { "type": "string" },
                    "message": { "type": "string" },
                    "priority": { "type": "integer", "description": "1 (min) to 5 (urgent)" },
                    "tags": { "type": "array", "items": { "type": "string" } }
                }),
                &["topic", "message"],
            )),
        ],
    }
}
