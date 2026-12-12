//! Daemon settings from `.env` (Continue-style: nothing hardcoded).

use agent_core::llm::RouterConfig;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Settings {
    pub bind_addr: String,
    pub database_url: String,
    pub storage_dir: PathBuf,
    pub api_token: String,
    pub default_max_steps: u32,
    pub token_budget: u32,
    pub akshar_url: Option<String>,
    pub vision_min_conf: f64,
    pub cloud_vision_on_sensitive: bool,
    pub router: RouterConfig,
}

impl Settings {
    pub fn from_lookup(get: impl Fn(&str) -> Option<String> + Copy) -> anyhow::Result<Self> {
        let g = |k: &str| get(k).filter(|v| !v.trim().is_empty());
        let api_token = g("LOCAL_API_TOKEN")
            .filter(|t| !t.contains("owner-dega"))
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "LOCAL_API_TOKEN missing in .env — set any long random string (e.g. `openssl rand -hex 24`)"
                )
            })?;
        if api_token.len() < 16 {
            anyhow::bail!("LOCAL_API_TOKEN too short (min 16 chars)");
        }
        let storage_dir = PathBuf::from(g("LOCAL_STORAGE_DIR").unwrap_or("./data/storage".into()));
        Ok(Self {
            bind_addr: g("BIND_ADDR").unwrap_or("127.0.0.1:8787".into()),
            database_url: g("DATABASE_URL")
                .unwrap_or_else(|| format!("sqlite://{}/agent.db", storage_dir.display())),
            storage_dir,
            api_token,
            default_max_steps: g("MAX_STEPS").and_then(|v| v.parse().ok()).unwrap_or(30),
            token_budget: g("SESSION_TOKEN_BUDGET")
                .and_then(|v| v.parse().ok())
                .unwrap_or(200_000),
            akshar_url: g("AKSHAR_URL").filter(|u| !u.eq_ignore_ascii_case("off")),
            vision_min_conf: g("VISION_C1_MIN_CONFIDENCE")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.6),
            cloud_vision_on_sensitive: g("CLOUD_VISION_ON_SENSITIVE")
                .map(|v| v == "true" || v == "1")
                .unwrap_or(false),
            router: RouterConfig::from_lookup(get),
        })
    }

    pub fn from_env() -> anyhow::Result<Self> {
        Self::from_lookup(|k| std::env::var(k).ok())
    }
}
