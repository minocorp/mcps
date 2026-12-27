use std::collections::BTreeMap;

use mcps_core::{
    crypto::{Vault, oauth_provider_secret_aad},
    types::OAuthProvider,
};
use mcps_store::Store;
use serde::Serialize;

use crate::{Result, upstream::env_oauth_prefix};

#[derive(Debug, Clone, Copy)]
pub struct ProviderPreset {
    pub slug: &'static str,
    pub display_name: &'static str,
    pub authorization_endpoint: Option<&'static str>,
    pub token_endpoint: Option<&'static str>,
    pub issuer: Option<&'static str>,
    pub omit_resource_param: bool,
    pub extra_auth_params: &'static [(&'static str, &'static str)],
    pub token_endpoint_auth_method: Option<&'static str>,
    pub setup_url: &'static str,
    pub notes: &'static str,
}

const GOOGLE_EXTRA_PARAMS: &[(&str, &str)] = &[
    ("access_type", "offline"),
    ("prompt", "consent"),
    ("include_granted_scopes", "true"),
];

pub const KNOWN_PROVIDER_PRESETS: &[ProviderPreset] = &[
    ProviderPreset {
        slug: "google",
        display_name: "Google (Workspace & Cloud)",
        authorization_endpoint: Some("https://accounts.google.com/o/oauth2/v2/auth"),
        token_endpoint: Some("https://oauth2.googleapis.com/token"),
        issuer: Some("https://accounts.google.com"),
        omit_resource_param: true,
        extra_auth_params: GOOGLE_EXTRA_PARAMS,
        token_endpoint_auth_method: Some("client_secret_post"),
        setup_url: "https://console.cloud.google.com/apis/credentials",
        notes: "One Google Cloud OAuth Web client powers all 53+ Google Workspace and Google Cloud MCP servers. Use Internal app type for Workspace orgs to skip verification.",
    },
    ProviderPreset {
        slug: "microsoft",
        display_name: "Microsoft 365 & Azure (Entra ID)",
        authorization_endpoint: Some(
            "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
        ),
        token_endpoint: Some("https://login.microsoftonline.com/common/oauth2/v2.0/token"),
        issuer: Some("https://login.microsoftonline.com/common/v2.0"),
        omit_resource_param: true,
        extra_auth_params: &[],
        token_endpoint_auth_method: Some("client_secret_post"),
        setup_url: "https://portal.azure.com/#view/Microsoft_AAD_RegisteredApps/ApplicationsListBlade",
        notes: "One Microsoft Entra ID App Registration powers Outlook Mail, Calendar, OneDrive, Teams, To Do, and Azure connectors.",
    },
    ProviderPreset {
        slug: "github",
        display_name: "GitHub",
        authorization_endpoint: Some("https://github.com/login/oauth/authorize"),
        token_endpoint: Some("https://github.com/login/oauth/access_token"),
        issuer: None,
        omit_resource_param: true,
        extra_auth_params: &[],
        token_endpoint_auth_method: Some("client_secret_post"),
        setup_url: "https://github.com/settings/developers",
        notes: "Shared GitHub OAuth app for personal GitHub authentication.",
    },
    ProviderPreset {
        slug: "slack",
        display_name: "Slack",
        authorization_endpoint: None,
        token_endpoint: None,
        issuer: None,
        omit_resource_param: false,
        extra_auth_params: &[],
        token_endpoint_auth_method: None,
        setup_url: "https://api.slack.com/apps",
        notes: "Pre-registered Slack app for Slack's remote MCP server.",
    },
    ProviderPreset {
        slug: "discord",
        display_name: "Discord",
        authorization_endpoint: Some("https://discord.com/oauth2/authorize"),
        token_endpoint: Some("https://discord.com/api/oauth2/token"),
        issuer: None,
        omit_resource_param: true,
        extra_auth_params: &[],
        token_endpoint_auth_method: Some("client_secret_post"),
        setup_url: "https://discord.com/developers/applications",
        notes: "Discord OAuth2 application for Discord connector.",
    },
    ProviderPreset {
        slug: "spotify",
        display_name: "Spotify",
        authorization_endpoint: Some("https://accounts.spotify.com/authorize"),
        token_endpoint: Some("https://accounts.spotify.com/api/token"),
        issuer: None,
        omit_resource_param: true,
        extra_auth_params: &[],
        token_endpoint_auth_method: Some("client_secret_basic"),
        setup_url: "https://developer.spotify.com/dashboard",
        notes: "Spotify Developer App for playback and playlist management.",
    },
    ProviderPreset {
        slug: "bitbucket",
        display_name: "Bitbucket",
        authorization_endpoint: Some("https://bitbucket.org/site/oauth2/authorize"),
        token_endpoint: Some("https://bitbucket.org/site/oauth2/access_token"),
        issuer: None,
        omit_resource_param: true,
        extra_auth_params: &[],
        token_endpoint_auth_method: Some("client_secret_basic"),
        setup_url: "https://bitbucket.org/account/settings/oauth-consumers/",
        notes: "Bitbucket Cloud OAuth consumer.",
    },
    ProviderPreset {
        slug: "strava",
        display_name: "Strava",
        authorization_endpoint: Some("https://www.strava.com/oauth/authorize"),
        token_endpoint: Some("https://www.strava.com/oauth/token"),
        issuer: None,
        omit_resource_param: true,
        extra_auth_params: &[],
        token_endpoint_auth_method: Some("client_secret_post"),
        setup_url: "https://www.strava.com/settings/api",
        notes: "Strava API application for activity and fitness tracking.",
    },
    ProviderPreset {
        slug: "asana",
        display_name: "Asana",
        authorization_endpoint: None,
        token_endpoint: None,
        issuer: None,
        omit_resource_param: false,
        extra_auth_params: &[],
        token_endpoint_auth_method: None,
        setup_url: "https://app.asana.com/0/my-apps",
        notes: "Pre-registered Asana OAuth app.",
    },
    ProviderPreset {
        slug: "hubspot",
        display_name: "HubSpot",
        authorization_endpoint: None,
        token_endpoint: None,
        issuer: None,
        omit_resource_param: false,
        extra_auth_params: &[],
        token_endpoint_auth_method: None,
        setup_url: "https://developers.hubspot.com/",
        notes: "Pre-registered HubSpot OAuth app.",
    },
    ProviderPreset {
        slug: "box",
        display_name: "Box",
        authorization_endpoint: None,
        token_endpoint: None,
        issuer: None,
        omit_resource_param: false,
        extra_auth_params: &[],
        token_endpoint_auth_method: None,
        setup_url: "https://app.box.com/developers/console",
        notes: "Pre-registered Box OAuth app.",
    },
    ProviderPreset {
        slug: "zoom",
        display_name: "Zoom",
        authorization_endpoint: None,
        token_endpoint: None,
        issuer: None,
        omit_resource_param: false,
        extra_auth_params: &[],
        token_endpoint_auth_method: None,
        setup_url: "https://marketplace.zoom.us/",
        notes: "Pre-registered Zoom OAuth app.",
    },
    ProviderPreset {
        slug: "docusign",
        display_name: "DocuSign",
        authorization_endpoint: None,
        token_endpoint: None,
        issuer: None,
        omit_resource_param: false,
        extra_auth_params: &[],
        token_endpoint_auth_method: None,
        setup_url: "https://admindemo.docusign.com/apps-and-keys",
        notes: "Pre-registered DocuSign OAuth app.",
    },
    ProviderPreset {
        slug: "xero",
        display_name: "Xero",
        authorization_endpoint: None,
        token_endpoint: None,
        issuer: None,
        omit_resource_param: false,
        extra_auth_params: &[],
        token_endpoint_auth_method: None,
        setup_url: "https://developer.xero.com/app/manage",
        notes: "Pre-registered Xero OAuth app.",
    },
    ProviderPreset {
        slug: "reddit",
        display_name: "Reddit",
        authorization_endpoint: Some("https://www.reddit.com/api/v1/authorize"),
        token_endpoint: Some("https://www.reddit.com/api/v1/access_token"),
        issuer: None,
        omit_resource_param: true,
        extra_auth_params: &[("duration", "permanent")],
        token_endpoint_auth_method: Some("client_secret_basic"),
        setup_url: "https://www.reddit.com/prefs/apps",
        notes: "Reddit OAuth web app for authenticated posting and browsing.",
    },
];

pub fn find_provider_preset(slug: &str) -> Option<&'static ProviderPreset> {
    KNOWN_PROVIDER_PRESETS
        .iter()
        .find(|p| p.slug.eq_ignore_ascii_case(slug))
}

pub fn preset_extra_params(preset: &ProviderPreset) -> BTreeMap<String, String> {
    preset
        .extra_auth_params
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

pub fn decrypt_provider_secret(vault: &Vault, slug: &str, stored: &str) -> Result<String> {
    let aad = oauth_provider_secret_aad(slug);
    Ok(vault.decrypt_prefixed_string(stored, &aad)?)
}

#[derive(Debug, Clone, Serialize)]
pub struct ProviderView {
    pub slug: String,
    pub display_name: String,
    pub configured: bool,
    pub source: String,
    pub client_id: Option<String>,
    pub has_secret: bool,
    pub authorization_endpoint: Option<String>,
    pub token_endpoint: Option<String>,
    pub issuer: Option<String>,
    pub omit_resource_param: bool,
    pub default_extra_auth_params: BTreeMap<String, String>,
    pub setup_url: Option<String>,
    pub notes: String,
    pub env_prefix: String,
}

pub async fn list_provider_views(store: &Store) -> Result<Vec<ProviderView>> {
    let db_rows = store.list_oauth_providers().await?;
    let mut by_slug: BTreeMap<String, OAuthProvider> =
        db_rows.into_iter().map(|p| (p.slug.clone(), p)).collect();

    let mut views = Vec::new();
    for preset in KNOWN_PROVIDER_PRESETS {
        let db = by_slug.remove(preset.slug);
        views.push(build_view(Some(preset), db.as_ref()));
    }
    for (_, custom) in by_slug {
        views.push(build_view(None, Some(&custom)));
    }
    Ok(views)
}

pub async fn is_provider_ready(store: &Store, provider_slug: &str) -> bool {
    if crate::upstream::is_env_oauth_configured(provider_slug) {
        return true;
    }
    store
        .get_oauth_provider(provider_slug)
        .await
        .ok()
        .flatten()
        .and_then(|p| p.client_id)
        .is_some_and(|id| !id.trim().is_empty())
}

fn build_view(preset: Option<&ProviderPreset>, db: Option<&OAuthProvider>) -> ProviderView {
    let slug = db
        .map(|p| p.slug.clone())
        .or_else(|| preset.map(|p| p.slug.to_owned()))
        .unwrap_or_default();
    let env_client = crate::upstream::env_oauth_client(&slug);
    let db_client_id = db
        .and_then(|p| p.client_id.clone())
        .filter(|s| !s.trim().is_empty());
    let db_has_secret = db
        .and_then(|p| p.client_secret.as_deref())
        .is_some_and(|s| !s.trim().is_empty());

    let (configured, source, client_id, has_secret) = if let Some(cid) = db_client_id {
        (true, "database".to_owned(), Some(cid), db_has_secret)
    } else if let Some(env) = env_client {
        (
            true,
            "env".to_owned(),
            Some(env.client_id),
            env.client_secret.is_some(),
        )
    } else {
        (false, "none".to_owned(), None, false)
    };

    let display_name = db
        .map(|p| p.display_name.clone())
        .or_else(|| preset.map(|p| p.display_name.to_owned()))
        .unwrap_or_else(|| slug.clone());

    let authorization_endpoint = db
        .and_then(|p| p.authorization_endpoint.clone())
        .or_else(|| preset.and_then(|p| p.authorization_endpoint.map(ToOwned::to_owned)));

    let token_endpoint = db
        .and_then(|p| p.token_endpoint.clone())
        .or_else(|| preset.and_then(|p| p.token_endpoint.map(ToOwned::to_owned)));

    let issuer = db
        .and_then(|p| p.issuer.clone())
        .or_else(|| preset.and_then(|p| p.issuer.map(ToOwned::to_owned)));

    let omit_resource_param = db
        .map(|p| p.omit_resource_param)
        .or_else(|| preset.map(|p| p.omit_resource_param))
        .unwrap_or(false);

    let default_extra_auth_params = db
        .filter(|p| !p.default_extra_auth_params.is_empty())
        .map(|p| p.default_extra_auth_params.clone())
        .or_else(|| preset.map(preset_extra_params))
        .unwrap_or_default();

    let setup_url = db
        .and_then(|p| p.setup_url.clone())
        .or_else(|| preset.map(|p| p.setup_url.to_owned()));

    let notes = preset.map_or_else(String::new, |p| p.notes.to_owned());
    let env_prefix = env_oauth_prefix(&slug);

    ProviderView {
        slug,
        display_name,
        configured,
        source,
        client_id,
        has_secret,
        authorization_endpoint,
        token_endpoint,
        issuer,
        omit_resource_param,
        default_extra_auth_params,
        setup_url,
        notes,
        env_prefix,
    }
}
