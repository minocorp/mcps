mod commands;
mod config;
mod http;
mod telemetry;

use std::{net::SocketAddr, sync::Arc};

use anyhow::Result;
use clap::{Parser, Subcommand};
use mcps_auth::{
    cloudflare::CloudflareProvider,
    local::LocalProvider,
    oidc::{OidcConfig, OidcProvider},
    provider::{AuthMode, IdentityProvider},
};
use mcps_gateway::Gateway;
use mcps_store::Store;

use crate::{
    config::ServeConfig,
    http::{AppState, build_router},
    telemetry::init_telemetry,
};

#[derive(Debug, Parser)]
#[command(name = "mcps", version, about = "Single-binary MCP & Skills hub")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    Serve {
        #[arg(long)]
        listen: Option<SocketAddr>,
    },
    Connect {
        url: String,
        #[arg(long)]
        only: Option<String>,
        #[arg(long, env = "MCPS_TOKEN")]
        token: Option<String>,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        clean: bool,
        #[arg(long, default_value_t = true)]
        pi_skill: bool,
    },
    Import {
        url: String,
        #[arg(long, env = "MCPS_TOKEN")]
        token: Option<String>,
        #[arg(long)]
        dry_run: bool,
    },
    Tools {
        query: Option<String>,
        #[arg(long, env = "MCPS_URL")]
        url: String,
        #[arg(long, env = "MCPS_TOKEN")]
        token: String,
    },
    Call {
        server: String,
        tool: String,
        args: Option<String>,
        #[arg(long, env = "MCPS_URL")]
        url: String,
        #[arg(long, env = "MCPS_TOKEN")]
        token: String,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Serve { listen } => run_serve(listen).await,
        Command::Connect {
            url,
            only,
            token,
            dry_run,
            clean,
            pi_skill,
        } => commands::run_connect(&url, only.as_deref(), token, dry_run, clean, pi_skill),
        Command::Import {
            url,
            token,
            dry_run,
        } => commands::run_import(&url, token.as_deref(), dry_run).await,
        Command::Tools { query, url, token } => {
            commands::run_tools(&url, &token, query.as_deref()).await
        }
        Command::Call {
            server,
            tool,
            args,
            url,
            token,
        } => commands::run_call(&url, &token, &server, &tool, args.as_deref()).await,
    }
}

async fn run_serve(listen_override: Option<SocketAddr>) -> Result<()> {
    let cfg = ServeConfig::from_env(listen_override)?;
    let telemetry_guard = init_telemetry(cfg.otlp_endpoint.as_deref());

    let store = Store::connect(&cfg.database_url).await?;
    let http_client = reqwest::Client::builder()
        .user_agent(format!("mcps/{}", env!("CARGO_PKG_VERSION")))
        .build()?;

    let (identity_provider, oidc_provider): (Arc<dyn IdentityProvider>, Option<Arc<OidcProvider>>) =
        match cfg.auth_mode {
            AuthMode::Local => (Arc::new(LocalProvider::default()), None),
            AuthMode::Cloudflare => {
                let team = cfg.cf_team_domain.clone().unwrap_or_default();
                let aud = cfg.cf_aud.clone().unwrap_or_default();
                (
                    Arc::new(CloudflareProvider::new(&team, aud, http_client.clone())),
                    None,
                )
            }
            AuthMode::Oidc => {
                let oidc = Arc::new(OidcProvider::new(
                    OidcConfig {
                        issuer: cfg.oidc_issuer.clone().unwrap_or_default(),
                        client_id: cfg.oidc_client_id.clone().unwrap_or_default(),
                        client_secret: cfg.oidc_client_secret.clone().unwrap_or_default(),
                        public_url: cfg.public_url.clone(),
                        cookie_secret: cfg.cookie_secret,
                    },
                    http_client.clone(),
                ));
                let as_provider: Arc<dyn IdentityProvider> = oidc.clone();
                (as_provider, Some(oidc))
            }
        };

    let gateway = Arc::new(Gateway::new(
        store,
        cfg.vault,
        http_client,
        cfg.public_url.clone(),
        cfg.allow_stdio,
    ));

    let directory = http::directory::DirectoryState::new()?;

    let state = AppState {
        gateway: Arc::clone(&gateway),
        identity_provider,
        oidc_provider,
        directory,
        admin_emails: cfg.admin_emails,
        allow_stdio: cfg.allow_stdio,
    };

    let router = build_router(state);
    let listener = tokio::net::TcpListener::bind(cfg.listen).await?;
    tracing::info!(listen = %cfg.listen, public_url = %cfg.public_url, auth = cfg.auth_mode.as_str(), "mcps server listening");

    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    gateway.shutdown().await;
    telemetry_guard.shutdown();
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c().await.ok();
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            let _ = sig.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
}
