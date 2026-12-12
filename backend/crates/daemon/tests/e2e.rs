//! End-to-end: fake OpenAI-compatible LLM server + real daemon + a scripted
//! WebSocket "extension". Covers spec cases: auth, session-create,
//! observe/act loop, approval HOLD + reply, ledger rows, REST history.

use axum::routing::post;
use axum::{Json, Router};
use browser_agent::{app, config::Settings, AppState};
use futures::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use tokio_tungstenite::tungstenite::Message;

const TOKEN: &str = "test-token-0123456789abcdef";

async fn fake_llm(replies: Vec<&'static str>) -> String {
    let q = Arc::new(Mutex::new(replies.into_iter().collect::<VecDeque<_>>()));
    let r = Router::new().route(
        "/v1/chat/completions",
        post(move |Json(_body): Json<Value>| {
            let q = q.clone();
            async move {
                let c = q
                    .lock()
                    .unwrap()
                    .pop_front()
                    .unwrap_or(r#"{"action":"fail","summary":"eof"}"#);
                Json(json!({"choices":[{"message":{"content":c}}],"usage":{"total_tokens":42}}))
            }
        }),
    );
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, r).await.unwrap() });
    format!("http://{addr}/v1")
}

async fn daemon(llm_base: &str, dir: &std::path::Path) -> String {
    let mut env: HashMap<&str, String> = HashMap::new();
    env.insert("LOCAL_API_TOKEN", TOKEN.into());
    env.insert("LOCAL_STORAGE_DIR", dir.display().to_string());
    env.insert(
        "DATABASE_URL",
        format!("sqlite://{}/agent.db", dir.display()),
    );
    env.insert("CUSTOM_BASE_URL", llm_base.into());
    env.insert("CUSTOM_FAST_MODEL", "fake-model".into());
    env.insert("CUSTOM_VISION_MODEL", "fake-vl".into());
    let settings = Settings::from_lookup(|k| env.get(k).cloned()).unwrap();
    let state = AppState::new(settings).await.unwrap();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, app(state)).await.unwrap() });
    format!("127.0.0.1:{}", addr.port())
}

fn snapshot() -> Value {
    json!({
        "url": "http://localhost/demo/form", "title": "Demo",
        "elements": [
            {"ref":"e1","role":"textbox","name":"Full name","tag":"input"},
            {"ref":"e2","role":"textbox","name":"Password","tag":"input","inputType":"password","value":"[REDACTED:password]"},
            {"ref":"e3","role":"button","name":"Register","tag":"button","inputType":"submit"}
        ]
    })
}

#[tokio::test]
async fn ws_requires_token() {
    let dir = tempdir();
    let base = fake_llm(vec![]).await;
    let addr = daemon(&base, &dir).await;
    assert!(
        tokio_tungstenite::connect_async(format!("ws://{addr}/ws?token=wrong"))
            .await
            .is_err()
    );
    let r = reqwest::get(format!("http://{addr}/v1/sessions"))
        .await
        .unwrap();
    assert_eq!(r.status(), 401);
    let h: Value = reqwest::get(format!("http://{addr}/health"))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(h["llmConfigured"], true);
}

fn tempdir() -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("ba-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[tokio::test]
async fn full_session_with_approval() {
    let dir = tempdir();
    let base = fake_llm(vec![
        r#"{"thought":"fill name","status":"Naam bhar raha hai","action":"type","ref":"e1","text":"Sarvasva"}"#,
        r#"{"action":"click","ref":"e3","sensitive":"SUBMIT"}"#,
        r#"{"action":"done","summary":"Form submit ho gaya"}"#,
    ])
    .await;
    let addr = daemon(&base, &dir).await;
    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/ws?token={TOKEN}"))
        .await
        .unwrap();
    ws.send(Message::Text(
        json!({"type":"session.create","goal":"Register me","clientRef":"c1"})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();

    let mut session_id = String::new();
    let mut acted = vec![];
    let mut approvals = 0;
    let mut done: Option<Value> = None;
    while let Some(Ok(m)) = ws.next().await {
        let Message::Text(t) = m else { continue };
        let v: Value = serde_json::from_str(&t).unwrap();
        match v["type"].as_str().unwrap() {
            "session.created" => {
                assert_eq!(v["clientRef"], "c1");
                session_id = v["sessionId"].as_str().unwrap().to_string();
            }
            "observe.request" => {
                assert_eq!(v["mode"], "dom");
                ws.send(Message::Text(json!({"type":"observe.dom","sessionId":session_id,"requestId":v["requestId"],"snapshot":snapshot()}).to_string().into())).await.unwrap();
            }
            "approval.request" => {
                approvals += 1;
                assert_eq!(v["category"], "SUBMIT");
                assert_eq!(v["host"], "localhost");
                // HOLD: nothing happens until we answer.
                tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                assert!(acted.is_empty() || acted.len() == 1);
                ws.send(Message::Text(json!({"type":"approval.reply","sessionId":session_id,"stepId":v["stepId"],"decision":"ONCE"}).to_string().into())).await.unwrap();
            }
            "action" => {
                acted.push(v["action"].clone());
                ws.send(Message::Text(json!({"type":"step.result","sessionId":session_id,"stepId":v["stepId"],"ok":true,"latencyMs":3}).to_string().into())).await.unwrap();
            }
            "session.done" => {
                done = Some(v);
                break;
            }
            _ => {}
        }
    }
    let done = done.expect("session.done");
    assert_eq!(done["status"], "DONE");
    assert_eq!(done["summary"], "Form submit ho gaya");
    assert_eq!(approvals, 1);
    assert_eq!(acted[0]["kind"], "TYPE");
    assert_eq!(acted[1]["kind"], "CLICK");

    let c = reqwest::Client::new();
    let r: Value = c
        .get(format!("http://{addr}/v1/sessions/{session_id}"))
        .bearer_auth(TOKEN)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r["session"]["status"], "DONE");
    assert_eq!(r["session"]["siteHost"], "localhost");
    assert_eq!(r["steps"].as_array().unwrap().len(), 2);
    assert_eq!(r["steps"][1]["approval"], "ONCE");
    assert_eq!(r["steps"][0]["keyLabel"], "custom#1");
    assert!(r["session"]["tokensUsed"].as_i64().unwrap() >= 126);
}

#[tokio::test]
async fn takeover_stops_session_and_reattach_resends_pending() {
    let dir = tempdir();
    let base = fake_llm(vec![r#"{"action":"click","ref":"e1"}"#]).await;
    let addr = daemon(&base, &dir).await;
    let url = format!("ws://{addr}/ws?token={TOKEN}");
    let (mut ws, _) = tokio_tungstenite::connect_async(&url).await.unwrap();
    ws.send(Message::Text(
        json!({"type":"session.create","goal":"x"})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    let mut sid = String::new();
    // Wait for the first observe request, then drop the connection.
    while let Some(Ok(Message::Text(t))) = ws.next().await {
        let v: Value = serde_json::from_str(&t).unwrap();
        if v["type"] == "session.created" {
            sid = v["sessionId"].as_str().unwrap().into();
        }
        if v["type"] == "observe.request" {
            break;
        }
    }
    drop(ws);
    // Reconnect + attach: the pending observe.request must be re-sent.
    let (mut ws, _) = tokio_tungstenite::connect_async(&url).await.unwrap();
    ws.send(Message::Text(
        json!({"type":"session.attach","sessionId":sid})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    let mut got_observe = false;
    let mut final_status = String::new();
    while let Some(Ok(Message::Text(t))) = ws.next().await {
        let v: Value = serde_json::from_str(&t).unwrap();
        match v["type"].as_str().unwrap() {
            "observe.request" if !got_observe => {
                got_observe = true;
                ws.send(Message::Text(
                    json!({"type":"takeover","sessionId":sid})
                        .to_string()
                        .into(),
                ))
                .await
                .unwrap();
            }
            "session.done" => {
                final_status = v["status"].as_str().unwrap().into();
                break;
            }
            _ => {}
        }
    }
    assert!(got_observe);
    assert_eq!(final_status, "TAKEN_OVER");
}

#[tokio::test]
async fn blocklist_optimistic_lock() {
    let dir = tempdir();
    let base = fake_llm(vec![]).await;
    let addr = daemon(&base, &dir).await;
    let c = reqwest::Client::new();
    let u = format!("http://{addr}/v1/settings/blocklist");
    let b: Value = c
        .get(&u)
        .bearer_auth(TOKEN)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(b["revision"], 0);
    let r = c
        .put(&u)
        .bearer_auth(TOKEN)
        .json(&json!({"domains":["bank.com"],"revision":0}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let stale = c
        .put(&u)
        .bearer_auth(TOKEN)
        .json(&json!({"domains":["x.com"],"revision":0}))
        .send()
        .await
        .unwrap();
    assert_eq!(stale.status(), 409);
    let ok = c
        .put(&u)
        .bearer_auth(TOKEN)
        .json(&json!({"domains":["x.com"],"revision":1}))
        .send()
        .await
        .unwrap();
    assert_eq!(ok.status(), 200);
}
