use browser_agent::{app, config::Settings, AppState};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // .env from the current dir or backend/ (when run from the repo root).
    if dotenvy::dotenv().is_err() {
        let _ = dotenvy::from_filename("backend/.env");
    }
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,browser_agent=info,agent_core=info")),
        )
        .init();

    let settings = Settings::from_env()?;
    let bind = settings.bind_addr.clone();
    if !(bind.starts_with("127.") || bind.starts_with("localhost") || bind.starts_with("[::1]")) {
        tracing::warn!(%bind, "daemon is NOT bound to loopback — anyone on the network can reach it (token still required)");
    }
    let providers: Vec<String> = settings
        .router
        .providers
        .iter()
        .map(|p| {
            format!(
                "{} ({} key{})",
                p.name,
                p.keys.len(),
                if p.keys.len() == 1 { "" } else { "s" }
            )
        })
        .collect();
    if providers.is_empty() {
        tracing::warn!("no LLM provider configured — set NVIDIA_API_KEY / INFERWAY_API_KEY / CUSTOM_BASE_URL in .env");
    } else {
        tracing::info!(providers = %providers.join(", "), "LLM router ready");
    }
    let state = AppState::new(settings).await?;
    let listener = tokio::net::TcpListener::bind(&bind).await?;
    tracing::info!("browser-agent daemon on http://{bind}  (dashboard: http://{bind}/ , demo: http://{bind}/demo/form)");
    axum::serve(listener, app(state))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
