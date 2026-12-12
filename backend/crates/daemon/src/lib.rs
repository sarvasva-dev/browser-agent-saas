//! `browser-agent` daemon: axum HTTP + WebSocket gateway on 127.0.0.1,
//! SQLite ledger, local screenshots, dashboard and demo pages.

pub mod config;
pub mod db;
pub mod gateway;

use agent_core::llm::{Router as LlmRouter, Tier};
use agent_core::vision::{AksharClient, LocalOcr};
use axum::body::Body;
use axum::extract::{Path, Query, State, WebSocketUpgrade};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{delete, get};
use axum::{Json, Router};
use config::Settings;
use db::Store;
use serde::Deserialize;
use serde_json::json;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use subtle::ConstantTimeEq;

pub struct AppState {
    pub settings: Settings,
    pub store: Store,
    pub router: Arc<LlmRouter>,
    pub ocr: Option<Arc<dyn LocalOcr>>,
    pub sessions: Mutex<HashMap<String, Arc<gateway::SessionShared>>>,
    conn_seq: AtomicU64,
}

impl AppState {
    pub async fn new(settings: Settings) -> anyhow::Result<Arc<Self>> {
        std::fs::create_dir_all(&settings.storage_dir)?;
        let pool = db::connect(&settings.database_url).await?;
        let store = Store {
            pool,
            storage_dir: settings.storage_dir.clone(),
        };
        let orphans = store.fail_orphans().await?;
        if orphans > 0 {
            tracing::warn!(orphans, "marked interrupted sessions as FAILED");
        }
        let router = Arc::new(LlmRouter::new(settings.router.clone()));
        let ocr: Option<Arc<dyn LocalOcr>> = settings
            .akshar_url
            .clone()
            .map(|u| Arc::new(AksharClient::new(u)) as Arc<dyn LocalOcr>);
        Ok(Arc::new(Self {
            settings,
            store,
            router,
            ocr,
            sessions: Mutex::new(HashMap::new()),
            conn_seq: AtomicU64::new(1),
        }))
    }

    pub fn next_conn_id(&self) -> u64 {
        self.conn_seq.fetch_add(1, Ordering::Relaxed)
    }

    fn token_ok(&self, given: &str) -> bool {
        let want = self.settings.api_token.as_bytes();
        given.len() == want.len() && bool::from(given.as_bytes().ct_eq(want))
    }
}

pub fn app(state: Arc<AppState>) -> Router {
    Router::new()
        .route(
            "/",
            get(|| async { Html(include_str!("../assets/dashboard.html")) }),
        )
        .route(
            "/demo/form",
            get(|| async { Html(include_str!("../assets/demo_form.html")) }),
        )
        .route(
            "/demo/canvas",
            get(|| async { Html(include_str!("../assets/demo_canvas.html")) }),
        )
        .route("/health", get(health))
        .route("/ws", get(ws))
        .route("/v1/config", get(config_info))
        .route("/v1/sessions", get(list_sessions))
        .route("/v1/sessions/{id}", get(get_session).delete(delete_session))
        .route("/v1/screenshots/{session}/{file}", get(screenshot))
        .route(
            "/v1/settings/blocklist",
            get(get_blocklist).put(put_blocklist),
        )
        .route("/v1/grants", delete(clear_grants).get(list_grants))
        .layer(
            tower_http::cors::CorsLayer::new()
                .allow_origin(tower_http::cors::Any)
                .allow_methods(tower_http::cors::Any)
                .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE]),
        )
        .with_state(state)
}

type ApiResult<T> = Result<T, (StatusCode, String)>;

fn auth(state: &AppState, headers: &HeaderMap) -> ApiResult<()> {
    let given = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .unwrap_or("");
    if state.token_ok(given) {
        Ok(())
    } else {
        Err((StatusCode::UNAUTHORIZED, "bad or missing token".into()))
    }
}

fn internal(e: impl std::fmt::Display) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}

async fn health(State(s): State<Arc<AppState>>) -> Json<serde_json::Value> {
    Json(json!({
        "ok": true,
        "version": env!("CARGO_PKG_VERSION"),
        "llmConfigured": s.router.is_configured(),
        "visionConfigured": s.router.has_vision(),
        "localOcr": s.ocr.is_some(),
        "running": s.sessions.lock().unwrap().len(),
    }))
}

#[derive(Deserialize)]
struct WsQuery {
    token: Option<String>,
}

async fn ws(
    State(s): State<Arc<AppState>>,
    Query(q): Query<WsQuery>,
    headers: HeaderMap,
    up: WebSocketUpgrade,
) -> Response {
    let header_ok = auth(&s, &headers).is_ok();
    let query_ok = q.token.as_deref().map(|t| s.token_ok(t)).unwrap_or(false);
    if !header_ok && !query_ok {
        return (StatusCode::UNAUTHORIZED, "bad or missing token").into_response();
    }
    up.max_message_size(32 * 1024 * 1024)
        .on_upgrade(move |sock| gateway::handle_socket(s, sock))
}

async fn config_info(
    State(s): State<Arc<AppState>>,
    headers: HeaderMap,
) -> ApiResult<Json<serde_json::Value>> {
    auth(&s, &headers)?;
    let cfg = s.router.config();
    let providers: Vec<_> = cfg
        .providers
        .iter()
        .map(|p| {
            json!({
                "name": p.name,
                "baseUrl": p.base_url,
                "keys": p.keys.len(),
                "fast": p.model_for(Tier::Fast),
                "deep": p.model_for(Tier::Deep),
                "vision": p.model_for(Tier::Vision),
            })
        })
        .collect();
    Ok(Json(json!({
        "providers": providers,
        "strategy": cfg.strategy,
        "autoFallback": cfg.auto_fallback,
        "maxSteps": s.settings.default_max_steps,
        "aksharUrl": s.settings.akshar_url,
    })))
}

#[derive(Deserialize)]
struct ListQuery {
    limit: Option<i64>,
    q: Option<String>,
}

async fn list_sessions(
    State(s): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<ListQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    auth(&s, &headers)?;
    let rows = s
        .store
        .list_sessions(q.limit.unwrap_or(50).clamp(1, 500), q.q.as_deref())
        .await
        .map_err(internal)?;
    Ok(Json(json!({ "sessions": rows })))
}

async fn get_session(
    State(s): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<Json<serde_json::Value>> {
    auth(&s, &headers)?;
    let sess = s
        .store
        .get_session(&id)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "no such session".into()))?;
    let steps = s.store.steps(&id).await.map_err(internal)?;
    Ok(Json(json!({ "session": sess, "steps": steps })))
}

async fn delete_session(
    State(s): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    auth(&s, &headers)?;
    if s.sessions.lock().unwrap().contains_key(&id) {
        return Err((StatusCode::CONFLICT, "session is running".into()));
    }
    if s.store.delete_session(&id).await.map_err(internal)? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err((StatusCode::NOT_FOUND, "no such session".into()))
    }
}

async fn screenshot(
    State(s): State<Arc<AppState>>,
    headers: HeaderMap,
    Path((session, file)): Path<(String, String)>,
) -> ApiResult<Response> {
    auth(&s, &headers)?;
    let path = s
        .store
        .screenshot_path(&format!("{session}/{file}"))
        .ok_or((StatusCode::BAD_REQUEST, "bad path".into()))?;
    let bytes = tokio::fs::read(&path)
        .await
        .map_err(|_| (StatusCode::NOT_FOUND, "not found".to_string()))?;
    let mime = if file.ends_with(".png") {
        "image/png"
    } else {
        "image/jpeg"
    };
    Ok(([(header::CONTENT_TYPE, mime)], Body::from(bytes)).into_response())
}

async fn get_blocklist(
    State(s): State<Arc<AppState>>,
    headers: HeaderMap,
) -> ApiResult<Json<serde_json::Value>> {
    auth(&s, &headers)?;
    let (list, revision) = s.store.blocklist().await.map_err(internal)?;
    Ok(Json(json!({ "domains": list, "revision": revision })))
}

#[derive(Deserialize)]
struct BlocklistBody {
    domains: Vec<String>,
    revision: i64,
}

async fn put_blocklist(
    State(s): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(b): Json<BlocklistBody>,
) -> ApiResult<Json<serde_json::Value>> {
    auth(&s, &headers)?;
    let list: Vec<String> = b
        .domains
        .iter()
        .map(|d| d.trim().to_ascii_lowercase())
        .filter(|d| !d.is_empty())
        .collect();
    match s
        .store
        .set_blocklist(&list, b.revision)
        .await
        .map_err(internal)?
    {
        Some(rev) => Ok(Json(json!({ "domains": list, "revision": rev }))),
        None => Err((
            StatusCode::CONFLICT,
            "blocklist changed meanwhile — reload and retry".into(),
        )),
    }
}

async fn list_grants(
    State(s): State<Arc<AppState>>,
    headers: HeaderMap,
) -> ApiResult<Json<serde_json::Value>> {
    auth(&s, &headers)?;
    let g = s.store.grants().await.map_err(internal)?;
    let v: Vec<_> = g
        .iter()
        .map(|g| json!({"category": g.category, "host": g.host}))
        .collect();
    Ok(Json(json!({ "grants": v })))
}

async fn clear_grants(
    State(s): State<Arc<AppState>>,
    headers: HeaderMap,
) -> ApiResult<Json<serde_json::Value>> {
    auth(&s, &headers)?;
    let n = s.store.clear_grants().await.map_err(internal)?;
    Ok(Json(json!({ "removed": n })))
}
