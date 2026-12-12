//! LLM auto-switcher + key pool (Part 3 §10).
//!
//! Every provider is OpenAI-compatible (`POST {base}/chat/completions`), so a
//! single adapter serves Inferway, NVIDIA NIM, OpenRouter, Groq, Ollama, ...
//! The router chooses provider/model by tier and fails over on 429/402/5xx.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    /// Small prompt, simple step.
    Fast,
    /// Complex form / ambiguous DOM / replan after failure.
    Deep,
    /// Screenshot understanding (C2 cloud vision).
    Vision,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: Value,
}

impl ChatMessage {
    pub fn system(s: impl Into<String>) -> Self {
        Self {
            role: "system".into(),
            content: Value::String(s.into()),
        }
    }
    pub fn user(s: impl Into<String>) -> Self {
        Self {
            role: "user".into(),
            content: Value::String(s.into()),
        }
    }
    pub fn assistant(s: impl Into<String>) -> Self {
        Self {
            role: "assistant".into(),
            content: Value::String(s.into()),
        }
    }
    /// User message with an inline image (data URL).
    pub fn user_with_image(text: impl Into<String>, mime: &str, b64: &str) -> Self {
        Self {
            role: "user".into(),
            content: json!([
                {"type": "text", "text": text.into()},
                {"type": "image_url", "image_url": {"url": format!("data:{mime};base64,{b64}")}}
            ]),
        }
    }
}

#[derive(Debug, Clone)]
pub struct LlmRequest {
    pub tier: Tier,
    pub messages: Vec<ChatMessage>,
    pub json_mode: bool,
    pub max_tokens: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct LlmResponse {
    pub content: String,
    pub provider: String,
    pub model: String,
    pub key_label: String,
    pub tokens: u32,
    pub latency_ms: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum LlmError {
    #[error("no LLM provider configured for tier {0:?} — add an API key in .env / Settings")]
    NotConfigured(Tier),
    #[error("all LLM keys are rate-limited; retry in ~{0}s")]
    AllCoolingDown(u64),
    #[error("LLM request failed: {0}")]
    Failed(String),
}

#[async_trait]
pub trait LlmClient: Send + Sync {
    async fn complete(&self, req: LlmRequest) -> Result<LlmResponse, LlmError>;
}

// ---------------------------------------------------------------------------
// Configuration (Continue-style: everything from env / settings, no hardcode)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProviderConfig {
    pub name: String,
    pub base_url: String,
    /// Key pool. Empty string key = no auth (e.g. local Ollama).
    pub keys: Vec<String>,
    pub fast_model: Option<String>,
    pub deep_model: Option<String>,
    pub vision_model: Option<String>,
}

impl ProviderConfig {
    pub fn model_for(&self, tier: Tier) -> Option<&str> {
        match tier {
            Tier::Fast => self.fast_model.as_deref().or(self.deep_model.as_deref()),
            Tier::Deep => self.deep_model.as_deref().or(self.fast_model.as_deref()),
            Tier::Vision => self.vision_model.as_deref(),
        }
        .filter(|m| !m.is_empty())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Strategy {
    Auto,
    RoundRobin,
    /// Pin one provider by name (fallback to others still applies if enabled).
    Pinned,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouterConfig {
    pub providers: Vec<ProviderConfig>,
    pub strategy: Strategy,
    pub pinned: Option<String>,
    pub auto_fallback: bool,
    pub fast_token_limit: usize,
    pub timeout_ms: u64,
    pub max_retries: u32,
    pub temperature: f32,
    pub max_tokens: u32,
}

impl Default for RouterConfig {
    fn default() -> Self {
        Self {
            providers: vec![],
            strategy: Strategy::Auto,
            pinned: None,
            auto_fallback: true,
            fast_token_limit: 2500,
            timeout_ms: 30_000,
            max_retries: 2,
            temperature: 0.1,
            max_tokens: 800,
        }
    }
}

fn split_keys(v: &str) -> Vec<String> {
    v.split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && !s.contains("owner-dega"))
        .collect()
}

impl RouterConfig {
    /// Build from an env-like lookup (`std::env::var` in the daemon).
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Self {
        let g = |k: &str| get(k).filter(|v| !v.trim().is_empty());
        let mut providers = Vec::new();

        if let Some(keys) = g("INFERWAY_API_KEY") {
            providers.push(ProviderConfig {
                name: "inferway".into(),
                base_url: g("INFERWAY_BASE_URL").unwrap_or("https://api.inferway.ai/v1".into()),
                keys: split_keys(&keys),
                fast_model: g("INFERWAY_FAST_MODEL"),
                deep_model: g("INFERWAY_DEEP_MODEL"),
                vision_model: g("INFERWAY_VISION_MODEL"),
            });
        }
        if let Some(keys) = g("NVIDIA_API_KEY") {
            providers.push(ProviderConfig {
                name: "nvidia".into(),
                base_url: g("NVIDIA_BASE_URL")
                    .unwrap_or("https://integrate.api.nvidia.com/v1".into()),
                keys: split_keys(&keys),
                fast_model: g("NVIDIA_FAST_MODEL"),
                deep_model: g("NVIDIA_DOM_MODEL")
                    .or_else(|| Some("meta/llama-3.3-70b-instruct".into())),
                vision_model: g("NVIDIA_VISION_MODEL"),
            });
        }
        // Any other OpenAI-compatible endpoint (OpenRouter, Groq, Ollama, ...).
        if let Some(base) = g("CUSTOM_BASE_URL") {
            providers.push(ProviderConfig {
                name: g("CUSTOM_NAME").unwrap_or("custom".into()),
                base_url: base,
                keys: {
                    let k = split_keys(&g("CUSTOM_API_KEY").unwrap_or_default());
                    if k.is_empty() {
                        vec![String::new()]
                    } else {
                        k
                    }
                },
                fast_model: g("CUSTOM_FAST_MODEL"),
                deep_model: g("CUSTOM_DEEP_MODEL"),
                vision_model: g("CUSTOM_VISION_MODEL"),
            });
        }
        providers.retain(|p| !p.keys.is_empty());

        let strategy_raw = g("ROUTER_STRATEGY").unwrap_or("auto".into()).to_lowercase();
        let (strategy, pinned) = match strategy_raw.as_str() {
            "auto" => (Strategy::Auto, None),
            "round_robin" => (Strategy::RoundRobin, None),
            other => (Strategy::Pinned, Some(other.to_string())),
        };
        let parse = |k: &str, d: u64| g(k).and_then(|v| v.parse().ok()).unwrap_or(d);
        Self {
            providers,
            strategy,
            pinned,
            auto_fallback: g("ROUTER_AUTO_FALLBACK")
                .map(|v| v != "false" && v != "0")
                .unwrap_or(true),
            fast_token_limit: parse("ROUTER_FAST_TOKEN_LIMIT", 2500) as usize,
            timeout_ms: parse("LLM_TIMEOUT_MS", 30_000),
            max_retries: parse("LLM_MAX_RETRIES", 2) as u32,
            temperature: g("LLM_TEMPERATURE")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.1),
            max_tokens: parse("LLM_MAX_TOKENS", 800) as u32,
        }
    }

    pub fn from_env() -> Self {
        Self::from_lookup(|k| std::env::var(k).ok())
    }
}

// ---------------------------------------------------------------------------
// Router
// ---------------------------------------------------------------------------

/// Preferred provider order per tier for the `auto` strategy (doc §10 table).
fn auto_preference(tier: Tier) -> &'static [&'static str] {
    match tier {
        Tier::Fast => &["inferway", "custom", "nvidia"],
        Tier::Deep => &["nvidia", "custom", "inferway"],
        Tier::Vision => &["nvidia", "inferway", "custom"],
    }
}

pub struct Router {
    cfg: RouterConfig,
    http: reqwest::Client,
    /// key label -> cooldown until
    cooldown: Mutex<HashMap<String, (Instant, u32)>>,
    rr: Mutex<usize>,
}

impl Router {
    pub fn new(cfg: RouterConfig) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_millis(cfg.timeout_ms))
            .build()
            .expect("http client");
        Self {
            cfg,
            http,
            cooldown: Mutex::new(HashMap::new()),
            rr: Mutex::new(0),
        }
    }

    pub fn config(&self) -> &RouterConfig {
        &self.cfg
    }

    pub fn is_configured(&self) -> bool {
        !self.cfg.providers.is_empty()
    }

    pub fn has_vision(&self) -> bool {
        self.cfg
            .providers
            .iter()
            .any(|p| p.model_for(Tier::Vision).is_some())
    }

    /// Pick the tier for a text prompt of `tokens` size.
    pub fn tier_for(&self, tokens: usize, struggling: bool) -> Tier {
        if struggling || tokens > self.cfg.fast_token_limit {
            Tier::Deep
        } else {
            Tier::Fast
        }
    }

    /// Ordered (provider index, model) candidates for a tier.
    fn candidates(&self, tier: Tier) -> Vec<(usize, String)> {
        let ps = &self.cfg.providers;
        let mut order: Vec<usize> = (0..ps.len()).collect();
        match self.cfg.strategy {
            Strategy::Auto => {
                let pref = auto_preference(tier);
                order.sort_by_key(|&i| {
                    let n = ps[i].name.as_str();
                    pref.iter().position(|p| *p == n).unwrap_or_else(|| {
                        if pref.contains(&"custom") {
                            1
                        } else {
                            9
                        }
                    })
                });
            }
            Strategy::RoundRobin => {
                let mut rr = self.rr.lock().unwrap();
                *rr = rr.wrapping_add(1);
                let n = order.len().max(1);
                order.rotate_left(*rr % n);
            }
            Strategy::Pinned => {
                let pin = self.cfg.pinned.clone().unwrap_or_default();
                order.sort_by_key(|&i| if ps[i].name == pin { 0 } else { 1 });
            }
        }
        let mut out: Vec<(usize, String)> = order
            .into_iter()
            .filter_map(|i| ps[i].model_for(tier).map(|m| (i, m.to_string())))
            .collect();
        if !self.cfg.auto_fallback {
            out.truncate(1);
        }
        out
    }

    fn key_available(&self, label: &str) -> Result<(), u64> {
        let cd = self.cooldown.lock().unwrap();
        match cd.get(label) {
            Some((until, _)) if *until > Instant::now() => {
                Err(until.saturating_duration_since(Instant::now()).as_secs() + 1)
            }
            _ => Ok(()),
        }
    }

    fn cool(&self, label: &str, retry_after: Option<u64>) {
        let mut cd = self.cooldown.lock().unwrap();
        let strikes = cd.get(label).map(|(_, s)| *s).unwrap_or(0) + 1;
        let secs = retry_after.unwrap_or_else(|| (5u64 << strikes.min(6)).min(300));
        cd.insert(
            label.to_string(),
            (Instant::now() + Duration::from_secs(secs), strikes),
        );
    }

    fn clear(&self, label: &str) {
        self.cooldown.lock().unwrap().remove(label);
    }

    async fn call(
        &self,
        p: &ProviderConfig,
        key: &str,
        model: &str,
        req: &LlmRequest,
        json_mode: bool,
    ) -> Result<(String, u32), CallError> {
        let url = format!("{}/chat/completions", p.base_url.trim_end_matches('/'));
        let mut body = json!({
            "model": model,
            "messages": req.messages,
            "temperature": self.cfg.temperature,
            "max_tokens": req.max_tokens.unwrap_or(self.cfg.max_tokens),
            "stream": false,
        });
        if json_mode {
            body["response_format"] = json!({"type": "json_object"});
        }
        let mut rb = self.http.post(&url).json(&body);
        if !key.is_empty() {
            rb = rb.bearer_auth(key);
        }
        let resp = rb
            .send()
            .await
            .map_err(|e| CallError::Retryable(None, e.to_string()))?;
        let status = resp.status();
        let retry_after = resp
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<u64>().ok());
        let text = resp.text().await.unwrap_or_default();
        if status.as_u16() == 429 || status.as_u16() == 402 || status.is_server_error() {
            return Err(CallError::Retryable(
                retry_after,
                format!("{status}: {}", crate::protocol::truncate(&text, 200)),
            ));
        }
        if status.as_u16() == 401 || status.as_u16() == 403 {
            return Err(CallError::BadKey(format!("{status}")));
        }
        if !status.is_success() {
            return Err(CallError::Bad(format!(
                "{status}: {}",
                crate::protocol::truncate(&text, 300)
            )));
        }
        let v: ChatResponse =
            serde_json::from_str(&text).map_err(|e| CallError::Bad(format!("bad json: {e}")))?;
        let content = v
            .choices
            .into_iter()
            .next()
            .and_then(|c| c.message.content)
            .unwrap_or_default();
        let tokens = v.usage.map(|u| u.total_tokens).unwrap_or(0);
        Ok((content, tokens))
    }
}

enum CallError {
    Retryable(Option<u64>, String),
    BadKey(String),
    Bad(String),
}

#[derive(Deserialize)]
struct ChatResponse {
    choices: Vec<Choice>,
    usage: Option<Usage>,
}
#[derive(Deserialize)]
struct Choice {
    message: ChoiceMsg,
}
#[derive(Deserialize)]
struct ChoiceMsg {
    content: Option<String>,
}
#[derive(Deserialize)]
struct Usage {
    #[serde(default)]
    total_tokens: u32,
}

#[async_trait]
impl LlmClient for Router {
    async fn complete(&self, req: LlmRequest) -> Result<LlmResponse, LlmError> {
        let cands = self.candidates(req.tier);
        if cands.is_empty() {
            return Err(LlmError::NotConfigured(req.tier));
        }
        let mut last_err = String::new();
        let mut min_wait: Option<u64> = None;
        for (pi, model) in cands {
            let p = &self.cfg.providers[pi];
            for (ki, key) in p.keys.iter().enumerate() {
                let label = format!("{}#{}", p.name, ki + 1);
                if let Err(wait) = self.key_available(&label) {
                    min_wait = Some(min_wait.map_or(wait, |m| m.min(wait)));
                    continue;
                }
                let mut json_mode = req.json_mode;
                let mut attempt = 0;
                loop {
                    let t0 = Instant::now();
                    match self.call(p, key, &model, &req, json_mode).await {
                        Ok((content, tokens)) => {
                            self.clear(&label);
                            tracing::debug!(provider = %p.name, %model, key = %label, tokens, "llm ok");
                            return Ok(LlmResponse {
                                content,
                                provider: p.name.clone(),
                                model: model.clone(),
                                key_label: label,
                                tokens,
                                latency_ms: t0.elapsed().as_millis() as u64,
                            });
                        }
                        Err(CallError::Retryable(ra, msg)) => {
                            tracing::warn!(key = %label, %msg, "llm retryable error, failing over");
                            self.cool(&label, ra);
                            last_err = msg;
                            break;
                        }
                        Err(CallError::BadKey(msg)) => {
                            tracing::warn!(key = %label, %msg, "llm key rejected");
                            self.cool(&label, Some(3600));
                            last_err = format!("{label} rejected: {msg}");
                            break;
                        }
                        Err(CallError::Bad(msg)) => {
                            // Some providers reject response_format; retry once without it.
                            if json_mode {
                                json_mode = false;
                                continue;
                            }
                            attempt += 1;
                            last_err = msg;
                            if attempt > self.cfg.max_retries {
                                break;
                            }
                        }
                    }
                }
            }
        }
        if last_err.is_empty() {
            if let Some(w) = min_wait {
                return Err(LlmError::AllCoolingDown(w));
            }
        }
        Err(LlmError::Failed(last_err))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(vars: &[(&str, &str)]) -> RouterConfig {
        let m: HashMap<String, String> = vars
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        RouterConfig::from_lookup(|k| m.get(k).cloned())
    }

    #[test]
    fn env_parsing_and_placeholder_keys() {
        let c = cfg(&[
            ("INFERWAY_API_KEY", "***owner-dega***"),
            ("NVIDIA_API_KEY", "nvapi-a, nvapi-b"),
            ("NVIDIA_VISION_MODEL", "qwen/qwen2.5-vl-72b-instruct"),
        ]);
        assert_eq!(c.providers.len(), 1);
        assert_eq!(c.providers[0].keys, vec!["nvapi-a", "nvapi-b"]);
        assert_eq!(
            c.providers[0].model_for(Tier::Fast),
            Some("meta/llama-3.3-70b-instruct")
        );
    }

    #[test]
    fn auto_order_by_tier() {
        let c = cfg(&[
            ("INFERWAY_API_KEY", "k1"),
            ("INFERWAY_FAST_MODEL", "qwen-fast"),
            ("INFERWAY_VISION_MODEL", "qwen-vl"),
            ("NVIDIA_API_KEY", "k2"),
            ("NVIDIA_VISION_MODEL", "nim-vl"),
        ]);
        let r = Router::new(c);
        let fast = r.candidates(Tier::Fast);
        assert_eq!(r.cfg.providers[fast[0].0].name, "inferway");
        let deep = r.candidates(Tier::Deep);
        assert_eq!(r.cfg.providers[deep[0].0].name, "nvidia");
        let vis = r.candidates(Tier::Vision);
        assert_eq!(vis[0].1, "nim-vl");
        assert_eq!(vis.len(), 2);
    }

    #[test]
    fn cooldown_marks_key() {
        let r = Router::new(cfg(&[("NVIDIA_API_KEY", "k")]));
        assert!(r.key_available("nvidia#1").is_ok());
        r.cool("nvidia#1", Some(30));
        assert!(r.key_available("nvidia#1").is_err());
        r.clear("nvidia#1");
        assert!(r.key_available("nvidia#1").is_ok());
    }

    #[tokio::test]
    async fn unconfigured_errors() {
        let r = Router::new(RouterConfig::default());
        let e = r
            .complete(LlmRequest {
                tier: Tier::Fast,
                messages: vec![],
                json_mode: true,
                max_tokens: None,
            })
            .await
            .unwrap_err();
        assert!(matches!(e, LlmError::NotConfigured(Tier::Fast)));
    }
}
