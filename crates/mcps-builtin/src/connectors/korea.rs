use serde_json::json;

use crate::rest::{AuthPlacement, RestConnectorSpec, RestTool, obj_schema};

pub const KINDS: &[&str] = &[
    "naver",
    "kakao",
    "toss_payments",
    "channel_io",
    "dart_kr",
    "solapi",
];

pub fn find(kind: &str) -> Option<RestConnectorSpec> {
    match kind {
        "naver" => Some(naver()),
        "kakao" => Some(kakao()),
        "toss_payments" => Some(toss_payments()),
        "channel_io" => Some(channel_io()),
        "dart_kr" => Some(dart_kr()),
        "solapi" => Some(solapi()),
        _ => None,
    }
}

fn naver() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "naver",
        default_base_url: "https://openapi.naver.com/v1",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "search_web",
                "Search Naver web documents.",
                "/search/webkr.json",
            )
            .query(&["query", "display", "start"])
            .schema(obj_schema(
                json!({
                    "query": { "type": "string" },
                    "display": { "type": "integer", "default": 10 },
                    "start": { "type": "integer" }
                }),
                &["query"],
            )),
            RestTool::get(
                "search_news",
                "Search Naver news articles.",
                "/search/news.json",
            )
            .query(&["query", "display", "sort"])
            .schema(obj_schema(
                json!({
                    "query": { "type": "string" },
                    "display": { "type": "integer", "default": 10 },
                    "sort": { "type": "string", "description": "sim or date" }
                }),
                &["query"],
            )),
            RestTool::get(
                "search_blog",
                "Search Naver blog posts.",
                "/search/blog.json",
            )
            .query(&["query", "display", "sort"])
            .schema(obj_schema(
                json!({
                    "query": { "type": "string" },
                    "display": { "type": "integer", "default": 10 },
                    "sort": { "type": "string" }
                }),
                &["query"],
            )),
            RestTool::get(
                "search_shopping",
                "Search Naver Shopping products and prices.",
                "/search/shop.json",
            )
            .query(&["query", "display", "sort"])
            .schema(obj_schema(
                json!({
                    "query": { "type": "string" },
                    "display": { "type": "integer", "default": 10 },
                    "sort": { "type": "string" }
                }),
                &["query"],
            )),
            RestTool::get(
                "search_local",
                "Search Korean local places on Naver.",
                "/search/local.json",
            )
            .query(&["query", "display"])
            .schema(obj_schema(
                json!({
                    "query": { "type": "string" },
                    "display": { "type": "integer", "default": 5 }
                }),
                &["query"],
            )),
        ],
    }
}

fn kakao() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "kakao",
        default_base_url: "https://dapi.kakao.com/v2",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "search_local_keyword",
                "Search places in Korea via Kakao Local keyword API.",
                "/local/search/keyword.json",
            )
            .query(&["query", "x", "y", "radius", "size"])
            .schema(obj_schema(
                json!({
                    "query": { "type": "string" },
                    "x": { "type": "string" },
                    "y": { "type": "string" },
                    "radius": { "type": "integer" },
                    "size": { "type": "integer" }
                }),
                &["query"],
            )),
            RestTool::get(
                "search_address",
                "Geocode a Korean address using Kakao Local API.",
                "/local/search/address.json",
            )
            .query(&["query", "size"])
            .schema(obj_schema(
                json!({
                    "query": { "type": "string" },
                    "size": { "type": "integer" }
                }),
                &["query"],
            )),
            RestTool::get("search_web", "Search Daum/Kakao web pages.", "/search/web")
                .query(&["query", "sort", "size"])
                .schema(obj_schema(
                    json!({
                        "query": { "type": "string" },
                        "sort": { "type": "string" },
                        "size": { "type": "integer" }
                    }),
                    &["query"],
                )),
            RestTool::get(
                "search_blog",
                "Search Korean blog posts via Kakao.",
                "/search/blog",
            )
            .query(&["query", "sort", "size"])
            .schema(obj_schema(
                json!({
                    "query": { "type": "string" },
                    "sort": { "type": "string" },
                    "size": { "type": "integer" }
                }),
                &["query"],
            )),
        ],
    }
}

fn toss_payments() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "toss_payments",
        default_base_url: "https://api.tosspayments.com/v1",
        config_url_key: None,
        auth_placement: AuthPlacement::BasicUserColonEmpty,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "get_payment",
                "Retrieve a Toss Payments transaction by paymentKey.",
                "/payments/{payment_key}",
            )
            .schema(obj_schema(
                json!({ "payment_key": { "type": "string" } }),
                &["payment_key"],
            )),
            RestTool::get(
                "get_payment_by_order_id",
                "Retrieve a Toss Payments transaction by orderId.",
                "/payments/orders/{order_id}",
            )
            .schema(obj_schema(
                json!({ "order_id": { "type": "string" } }),
                &["order_id"],
            )),
            RestTool::post(
                "cancel_payment",
                "Cancel or refund a Toss Payments transaction.",
                "/payments/{payment_key}/cancel",
            )
            .destructive()
            .schema(obj_schema(
                json!({
                    "payment_key": { "type": "string" },
                    "cancelReason": { "type": "string" },
                    "cancelAmount": { "type": "integer" }
                }),
                &["payment_key", "cancelReason"],
            )),
            RestTool::get(
                "list_settlements",
                "List Toss Payments settlements in a date range.",
                "/settlements",
            )
            .query(&["startDate", "endDate", "size"])
            .schema(obj_schema(
                json!({
                    "startDate": { "type": "string", "description": "YYYY-MM-DD" },
                    "endDate": { "type": "string", "description": "YYYY-MM-DD" },
                    "size": { "type": "integer" }
                }),
                &["startDate", "endDate"],
            )),
            RestTool::get(
                "list_transactions",
                "List Toss Payments transactions in a date range.",
                "/transactions",
            )
            .query(&["startDate", "endDate", "limit"])
            .schema(obj_schema(
                json!({
                    "startDate": { "type": "string" },
                    "endDate": { "type": "string" },
                    "limit": { "type": "integer" }
                }),
                &["startDate", "endDate"],
            )),
        ],
    }
}

fn channel_io() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "channel_io",
        default_base_url: "https://api.channel.io/open/v5",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "list_user_chats",
                "List Channel.io customer support chats.",
                "/user-chats",
            )
            .query(&["state", "limit"])
            .schema(obj_schema(
                json!({
                    "state": { "type": "string", "description": "opened, snoozed, closed" },
                    "limit": { "type": "integer" }
                }),
                &[],
            )),
            RestTool::get(
                "get_user_chat",
                "Get details of a Channel.io user chat.",
                "/user-chats/{chat_id}",
            )
            .schema(obj_schema(
                json!({ "chat_id": { "type": "string" } }),
                &["chat_id"],
            )),
            RestTool::get(
                "list_chat_messages",
                "Read messages inside a Channel.io user chat.",
                "/user-chats/{chat_id}/messages",
            )
            .query(&["limit"])
            .schema(obj_schema(
                json!({
                    "chat_id": { "type": "string" },
                    "limit": { "type": "integer" }
                }),
                &["chat_id"],
            )),
            RestTool::get(
                "get_user",
                "Get a Channel.io customer profile by ID.",
                "/users/{user_id}",
            )
            .schema(obj_schema(
                json!({ "user_id": { "type": "string" } }),
                &["user_id"],
            )),
        ],
    }
}

fn dart_kr() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "dart_kr",
        default_base_url: "https://opendart.fss.or.kr/api",
        config_url_key: None,
        auth_placement: AuthPlacement::QueryParam("crtfc_key"),
        default_headers: &[],
        tools: vec![
            RestTool::get("list_disclosures", "Search Korean FSS Open DART corporate disclosures.", "/list.json")
                .query(&["corp_code", "bgn_de", "end_de", "pblntf_ty", "page_count"])
                .schema(obj_schema(
                    json!({
                        "corp_code": { "type": "string", "description": "8-digit DART corp code" },
                        "bgn_de": { "type": "string", "description": "YYYYMMDD" },
                        "end_de": { "type": "string", "description": "YYYYMMDD" },
                        "pblntf_ty": { "type": "string" },
                        "page_count": { "type": "integer" }
                    }),
                    &[],
                )),
            RestTool::get("get_company_info", "Get corporate profile from Open DART.", "/company.json")
                .query(&["corp_code"])
                .schema(obj_schema(json!({ "corp_code": { "type": "string" } }), &["corp_code"])),
            RestTool::get("get_financial_statements", "Fetch single-company financial statements from Open DART.", "/fnlttSinglAcnt.json")
                .query(&["corp_code", "bsns_year", "reprt_code"])
                .schema(obj_schema(
                    json!({
                        "corp_code": { "type": "string" },
                        "bsns_year": { "type": "string", "description": "4-digit year e.g. 2025" },
                        "reprt_code": { "type": "string", "description": "11011 (annual), 11012 (half), 11013 (Q1), 11014 (Q3)" }
                    }),
                    &["corp_code", "bsns_year", "reprt_code"],
                )),
        ],
    }
}

fn solapi() -> RestConnectorSpec {
    RestConnectorSpec {
        kind: "solapi",
        default_base_url: "https://api.solapi.com",
        config_url_key: None,
        auth_placement: AuthPlacement::Header,
        default_headers: &[],
        tools: vec![
            RestTool::get(
                "get_balance",
                "Check Solapi SMS/KakaoTalk account balance.",
                "/cash/v1/balance",
            ),
            RestTool::get(
                "list_messages",
                "List recently sent Solapi messages.",
                "/messages/v4/list",
            )
            .query(&["limit"])
            .schema(obj_schema(json!({ "limit": { "type": "integer" } }), &[])),
            RestTool::post(
                "send_message",
                "Send an SMS/LMS/KakaoTalk message via Solapi.",
                "/messages/v4/send",
            )
            .destructive()
            .schema(obj_schema(
                json!({
                    "message": { "type": "object", "description": "{ to, from, text }" }
                }),
                &["message"],
            )),
        ],
    }
}
