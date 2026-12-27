use serde_json::json;

use crate::rest::{AuthPlacement, RestConnectorSpec, RestTool, obj_schema};

pub const KINDS: &[&str] = &[
    "bitbucket",
    "trello",
    "raindrop",
    "readwise",
    "outline",
    "plane",
    "ticktick",
    "ghost",
    "wordpress",
    "shopify_admin",
    "zendesk",
    "pipedrive",
    "freshdesk",
];

pub fn find(kind: &str) -> Option<RestConnectorSpec> {
    match kind {
        "bitbucket" => Some(bitbucket()),
        "trello" => Some(trello()),
        "raindrop" => Some(raindrop()),
        "readwise" => Some(readwise()),
        "outline" => Some(outline()),
        "plane" => Some(plane()),
        "ticktick" => Some(ticktick()),
        "ghost" => Some(ghost()),
        "wordpress" => Some(wordpress()),
        "shopify_admin" => Some(shopify_admin()),
        "zendesk" => Some(zendesk()),
        "pipedrive" => Some(pipedrive()),
        "freshdesk" => Some(freshdesk()),
        _ => None,
    }
}

fn bitbucket() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "bitbucket",
        default_base_url: "https://api.bitbucket.org/2.0",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "list_repositories",
                "List repositories in a Bitbucket workspace.",
                "/repositories/{workspace}",
            )
            .schema(obj_schema(
                json!({ "workspace": { "type": "string" } }),
                &["workspace"],
            )),
            RestTool::get(
                "list_pull_requests",
                "List pull requests for a Bitbucket repository.",
                "/repositories/{workspace}/{repo_slug}/pullrequests",
            )
            .query(&["state"])
            .schema(obj_schema(
                json!({
                    "workspace": { "type": "string" },
                    "repo_slug": { "type": "string" },
                    "state": { "type": "string" }
                }),
                &["workspace", "repo_slug"],
            )),
            RestTool::get(
                "list_pipelines",
                "List CI/CD pipelines for a Bitbucket repository.",
                "/repositories/{workspace}/{repo_slug}/pipelines/",
            )
            .schema(obj_schema(
                json!({
                    "workspace": { "type": "string" },
                    "repo_slug": { "type": "string" }
                }),
                &["workspace", "repo_slug"],
            )),
        ],
    }
}

fn trello() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "trello",
        default_base_url: "https://api.trello.com/1",
        config_url_key: None,
        auth_placement: AuthPlacement::QueryParam("token"),
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "list_boards",
                "List Trello boards for the authenticated member.",
                "/members/me/boards",
            )
            .query(&["key"])
            .schema(obj_schema(json!({ "key": { "type": "string" } }), &[])),
            RestTool::get(
                "list_board_lists",
                "List columns on a Trello board.",
                "/boards/{board_id}/lists",
            )
            .query(&["key"])
            .schema(obj_schema(
                json!({ "board_id": { "type": "string" }, "key": { "type": "string" } }),
                &["board_id"],
            )),
            RestTool::get(
                "list_board_cards",
                "List cards on a Trello board.",
                "/boards/{board_id}/cards",
            )
            .query(&["key"])
            .schema(obj_schema(
                json!({ "board_id": { "type": "string" }, "key": { "type": "string" } }),
                &["board_id"],
            )),
            RestTool::post("create_card", "Create a Trello card in a list.", "/cards")
                .query(&["key", "idList", "name", "desc"])
                .schema(obj_schema(
                    json!({
                        "idList": { "type": "string" },
                        "name": { "type": "string" },
                        "desc": { "type": "string" },
                        "key": { "type": "string" }
                    }),
                    &["idList", "name"],
                )),
        ],
    }
}

fn raindrop() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "raindrop",
        default_base_url: "https://api.raindrop.io/rest/v1",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "list_collections",
                "List Raindrop.io bookmark collections.",
                "/collections",
            ),
            RestTool::get(
                "search_bookmarks",
                "Search Raindrop.io bookmarks in a collection (0 = all).",
                "/raindrops/{collection_id}",
            )
            .query(&["search", "perpage", "page"])
            .schema(obj_schema(
                json!({
                    "collection_id": { "type": "integer", "default": 0 },
                    "search": { "type": "string" },
                    "perpage": { "type": "integer" },
                    "page": { "type": "integer" }
                }),
                &["collection_id"],
            )),
            RestTool::post(
                "create_bookmark",
                "Save a new bookmark to Raindrop.io.",
                "/raindrop",
            )
            .schema(obj_schema(
                json!({
                    "link": { "type": "string" },
                    "title": { "type": "string" },
                    "tags": { "type": "array", "items": { "type": "string" } }
                }),
                &["link"],
            )),
        ],
    }
}

fn readwise() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "readwise",
        default_base_url: "https://readwise.io/api",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "list_highlights",
                "List Readwise book and article highlights.",
                "/v2/highlights/",
            )
            .query(&["page_size", "updated__gt"])
            .schema(obj_schema(
                json!({
                    "page_size": { "type": "integer" },
                    "updated__gt": { "type": "string" }
                }),
                &[],
            )),
            RestTool::get(
                "list_books",
                "List sources/books saved in Readwise.",
                "/v2/books/",
            )
            .query(&["page_size", "category"])
            .schema(obj_schema(
                json!({
                    "page_size": { "type": "integer" },
                    "category": { "type": "string" }
                }),
                &[],
            )),
            RestTool::get(
                "list_reader_documents",
                "List saved articles in Readwise Reader.",
                "/v3/list/",
            )
            .query(&["location", "category", "updatedAfter"])
            .schema(obj_schema(
                json!({
                    "location": { "type": "string", "description": "new, later, archive, feed" },
                    "category": { "type": "string" },
                    "updatedAfter": { "type": "string" }
                }),
                &[],
            )),
            RestTool::post(
                "save_to_reader",
                "Save a URL into Readwise Reader.",
                "/v3/save/",
            )
            .schema(obj_schema(
                json!({
                    "url": { "type": "string" },
                    "tags": { "type": "array", "items": { "type": "string" } }
                }),
                &["url"],
            )),
        ],
    }
}

fn outline() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "outline",
        default_base_url: "https://app.getoutline.com",
        config_url_key: Some("base_url"),
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::post(
                "search_documents",
                "Search Outline wiki documents.",
                "/api/documents.search",
            )
            .read_only()
            .schema(obj_schema(
                json!({
                    "query": { "type": "string" },
                    "limit": { "type": "integer" }
                }),
                &["query"],
            )),
            RestTool::post(
                "get_document",
                "Fetch a full Outline wiki document by ID.",
                "/api/documents.info",
            )
            .read_only()
            .schema(obj_schema(json!({ "id": { "type": "string" } }), &["id"])),
            RestTool::post(
                "list_collections",
                "List Outline wiki collections.",
                "/api/collections.list",
            )
            .read_only(),
            RestTool::post(
                "create_document",
                "Create a new Outline wiki document.",
                "/api/documents.create",
            )
            .schema(obj_schema(
                json!({
                    "title": { "type": "string" },
                    "text": { "type": "string" },
                    "collectionId": { "type": "string" },
                    "publish": { "type": "boolean" }
                }),
                &["title", "text", "collectionId"],
            )),
        ],
    }
}

fn plane() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "plane",
        default_base_url: "https://api.plane.so",
        config_url_key: Some("base_url"),
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "list_projects",
                "List projects in a Plane workspace.",
                "/api/v1/workspaces/{workspace_slug}/projects/",
            )
            .schema(obj_schema(
                json!({ "workspace_slug": { "type": "string" } }),
                &["workspace_slug"],
            )),
            RestTool::get(
                "list_issues",
                "List work items in a Plane project.",
                "/api/v1/workspaces/{workspace_slug}/projects/{project_id}/issues/",
            )
            .schema(obj_schema(
                json!({
                    "workspace_slug": { "type": "string" },
                    "project_id": { "type": "string" }
                }),
                &["workspace_slug", "project_id"],
            )),
            RestTool::post(
                "create_issue",
                "Create a work item in a Plane project.",
                "/api/v1/workspaces/{workspace_slug}/projects/{project_id}/issues/",
            )
            .schema(obj_schema(
                json!({
                    "workspace_slug": { "type": "string" },
                    "project_id": { "type": "string" },
                    "name": { "type": "string" },
                    "description_html": { "type": "string" },
                    "priority": { "type": "string" }
                }),
                &["workspace_slug", "project_id", "name"],
            )),
        ],
    }
}

fn ticktick() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "ticktick",
        default_base_url: "https://api.ticktick.com/open/v1",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get("list_projects", "List TickTick task projects.", "/project"),
            RestTool::get(
                "get_project_data",
                "List tasks and columns inside a TickTick project.",
                "/project/{project_id}/data",
            )
            .schema(obj_schema(
                json!({ "project_id": { "type": "string" } }),
                &["project_id"],
            )),
            RestTool::post("create_task", "Create a new TickTick task.", "/task").schema(
                obj_schema(
                    json!({
                        "title": { "type": "string" },
                        "content": { "type": "string" },
                        "projectId": { "type": "string" },
                        "dueDate": { "type": "string" }
                    }),
                    &["title"],
                ),
            ),
        ],
    }
}

fn ghost() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "ghost",
        default_base_url: "",
        config_url_key: Some("base_url"),
        auth_placement: AuthPlacement::QueryParam("key"),
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "list_posts",
                "List published posts from a Ghost blog.",
                "/ghost/api/content/posts/",
            )
            .query(&["limit", "filter", "include"])
            .schema(obj_schema(
                json!({
                    "limit": { "type": "integer" },
                    "filter": { "type": "string" },
                    "include": { "type": "string" }
                }),
                &[],
            )),
            RestTool::get(
                "list_pages",
                "List Ghost CMS pages.",
                "/ghost/api/content/pages/",
            ),
            RestTool::get(
                "list_tags",
                "List Ghost CMS tags.",
                "/ghost/api/content/tags/",
            ),
        ],
    }
}

fn wordpress() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "wordpress",
        default_base_url: "",
        config_url_key: Some("base_url"),
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "list_posts",
                "List WordPress posts via WP REST API.",
                "/wp-json/wp/v2/posts",
            )
            .query(&["search", "per_page", "status"])
            .schema(obj_schema(
                json!({
                    "search": { "type": "string" },
                    "per_page": { "type": "integer" },
                    "status": { "type": "string" }
                }),
                &[],
            )),
            RestTool::get(
                "list_pages",
                "List WordPress pages.",
                "/wp-json/wp/v2/pages",
            )
            .query(&["search", "per_page"])
            .schema(obj_schema(
                json!({
                    "search": { "type": "string" },
                    "per_page": { "type": "integer" }
                }),
                &[],
            )),
            RestTool::post(
                "create_post",
                "Create a WordPress post or draft.",
                "/wp-json/wp/v2/posts",
            )
            .schema(obj_schema(
                json!({
                    "title": { "type": "string" },
                    "content": { "type": "string" },
                    "status": { "type": "string", "default": "draft" }
                }),
                &["title", "content"],
            )),
        ],
    }
}

fn shopify_admin() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "shopify_admin",
        default_base_url: "",
        config_url_key: Some("base_url"),
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "list_orders",
                "List Shopify store orders.",
                "/admin/api/2025-01/orders.json",
            )
            .query(&["status", "limit", "financial_status"])
            .schema(obj_schema(
                json!({
                    "status": { "type": "string", "default": "any" },
                    "limit": { "type": "integer" },
                    "financial_status": { "type": "string" }
                }),
                &[],
            )),
            RestTool::get(
                "list_products",
                "List Shopify products.",
                "/admin/api/2025-01/products.json",
            )
            .query(&["limit", "title", "status"])
            .schema(obj_schema(
                json!({
                    "limit": { "type": "integer" },
                    "title": { "type": "string" },
                    "status": { "type": "string" }
                }),
                &[],
            )),
            RestTool::get(
                "list_customers",
                "List Shopify customers.",
                "/admin/api/2025-01/customers.json",
            )
            .query(&["limit"])
            .schema(obj_schema(json!({ "limit": { "type": "integer" } }), &[])),
            RestTool::post(
                "graphql_query",
                "Run a Shopify Admin GraphQL query or mutation.",
                "/admin/api/2025-01/graphql.json",
            )
            .schema(obj_schema(
                json!({
                    "query": { "type": "string" },
                    "variables": { "type": "object" }
                }),
                &["query"],
            )),
        ],
    }
}

fn zendesk() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "zendesk",
        default_base_url: "",
        config_url_key: Some("base_url"),
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get("list_tickets", "List recent Zendesk support tickets.", "/api/v2/tickets.json")
                .query(&["page[size]"])
                .schema(obj_schema(json!({ "page[size]": { "type": "integer" } }), &[])),
            RestTool::get("get_ticket", "Get details of a Zendesk ticket.", "/api/v2/tickets/{ticket_id}.json")
                .schema(obj_schema(json!({ "ticket_id": { "type": "integer" } }), &["ticket_id"])),
            RestTool::get("search", "Search Zendesk tickets, users, and organizations.", "/api/v2/search.json")
                .query(&["query"])
                .schema(obj_schema(json!({ "query": { "type": "string" } }), &["query"])),
            RestTool::post("create_ticket", "Create a new Zendesk support ticket.", "/api/v2/tickets.json")
                .schema(obj_schema(
                    json!({ "ticket": { "type": "object", "description": "{ subject, comment: { body } }" } }),
                    &["ticket"],
                )),
        ],
    }
}

fn pipedrive() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "pipedrive",
        default_base_url: "https://api.pipedrive.com/v1",
        config_url_key: None,
        auth_placement: AuthPlacement::QueryParam("api_token"),
        default_headers: &[],
        tools: vec![
            RestTool::get("list_deals", "List CRM deals in Pipedrive.", "/deals")
                .query(&["status", "limit"])
                .schema(obj_schema(
                    json!({
                        "status": { "type": "string" },
                        "limit": { "type": "integer" }
                    }),
                    &[],
                )),
            RestTool::get(
                "search_items",
                "Search Pipedrive deals, persons, and organizations.",
                "/itemSearch",
            )
            .query(&["term", "item_types", "limit"])
            .schema(obj_schema(
                json!({
                    "term": { "type": "string" },
                    "item_types": { "type": "string" },
                    "limit": { "type": "integer" }
                }),
                &["term"],
            )),
            RestTool::post("create_deal", "Create a new Pipedrive deal.", "/deals").schema(
                obj_schema(
                    json!({
                        "title": { "type": "string" },
                        "value": { "type": "number" },
                        "currency": { "type": "string" }
                    }),
                    &["title"],
                ),
            ),
        ],
    }
}

fn freshdesk() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "freshdesk",
        default_base_url: "",
        config_url_key: Some("base_url"),
        auth_placement: AuthPlacement::BasicUserColonEmpty,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "list_tickets",
                "List Freshdesk support tickets.",
                "/api/v2/tickets",
            )
            .query(&["per_page", "filter"])
            .schema(obj_schema(
                json!({
                    "per_page": { "type": "integer" },
                    "filter": { "type": "string" }
                }),
                &[],
            )),
            RestTool::get(
                "get_ticket",
                "Get details of a Freshdesk ticket.",
                "/api/v2/tickets/{ticket_id}",
            )
            .schema(obj_schema(
                json!({ "ticket_id": { "type": "integer" } }),
                &["ticket_id"],
            )),
            RestTool::post(
                "create_ticket",
                "Create a Freshdesk support ticket.",
                "/api/v2/tickets",
            )
            .schema(obj_schema(
                json!({
                    "email": { "type": "string" },
                    "subject": { "type": "string" },
                    "description": { "type": "string" },
                    "priority": { "type": "integer" },
                    "status": { "type": "integer" }
                }),
                &["email", "subject", "description"],
            )),
        ],
    }
}
