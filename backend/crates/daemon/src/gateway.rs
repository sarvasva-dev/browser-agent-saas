//! WebSocket gateway (extension <-> daemon) and the WebSocket-backed
//! [`Driver`]. Each session runs as its own tokio task; a client that
//! reconnects (MV3 service worker restart) re-attaches with `session.attach`
//! and the pending request is re-sent.

use crate::AppState;
use agent_core::agent::{Agent, AgentConfig, Driver, DriverError, SessionInfo};
use agent_core::policy::Grants;
use agent_core::protocol::*;
use async_trait::async_trait;
use axum::extract::ws::{Message, WebSocket};
use futures::{SinkExt, StreamExt};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

pub type Outbound = mpsc::UnboundedSender<ServerMsg>;

/// Shared per-session routing state.
pub struct SessionShared {
    pub inbound: mpsc::UnboundedSender<ClientMsg>,
    pub outbound: Mutex<Option<(u64, Outbound)>>,
    pub disconnected_at: Mutex<Option<Instant>>,
    /// Request awaiting a client reply; re-sent on attach.
    pub pending: Mutex<Option<ServerMsg>>,
    pub last_status: Mutex<Option<ServerMsg>>,
}

impl SessionShared {
    fn send(&self, msg: ServerMsg) {
        if let Some((_, tx)) = self.outbound.lock().unwrap().as_ref() {
            let _ = tx.send(msg);
        }
    }
}

/// How long a session waits for a vanished client before giving up.
const RECONNECT_GRACE: Duration = Duration::from_secs(120);
/// Per-command budget for observe/act round trips (REA lesson 4).
const COMMAND_TIMEOUT: Duration = Duration::from_secs(60);

pub async fn handle_socket(state: Arc<AppState>, socket: WebSocket) {
    let conn_id = state.next_conn_id();
    let (mut sink, mut stream) = socket.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<ServerMsg>();
    let writer = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            let Ok(txt) = serde_json::to_string(&msg) else {
                continue;
            };
            if sink.send(Message::Text(txt.into())).await.is_err() {
                break;
            }
        }
    });
    let _ = tx.send(ServerMsg::Hello {
        version: env!("CARGO_PKG_VERSION").into(),
    });
    tracing::info!(conn_id, "client connected");

    while let Some(Ok(msg)) = stream.next().await {
        let text = match msg {
            Message::Text(t) => t.to_string(),
            Message::Binary(b) => String::from_utf8_lossy(&b).into_owned(),
            Message::Close(_) => break,
            _ => continue,
        };
        let parsed: ClientMsg = match serde_json::from_str(&text) {
            Ok(m) => m,
            Err(e) => {
                let _ = tx.send(ServerMsg::Error {
                    session_id: None,
                    message: format!("bad message: {e}"),
                });
                continue;
            }
        };
        handle_client_msg(&state, conn_id, &tx, parsed).await;
    }

    // Detach every session bound to this connection.
    for s in state.sessions.lock().unwrap().values() {
        let mut ob = s.outbound.lock().unwrap();
        if matches!(ob.as_ref(), Some((id, _)) if *id == conn_id) {
            *ob = None;
            *s.disconnected_at.lock().unwrap() = Some(Instant::now());
        }
    }
    writer.abort();
    tracing::info!(conn_id, "client disconnected");
}

fn session_id_of(m: &ClientMsg) -> Option<&str> {
    match m {
        ClientMsg::ObserveDom { session_id, .. }
        | ClientMsg::ObserveVision { session_id, .. }
        | ClientMsg::StepResult { session_id, .. }
        | ClientMsg::ApprovalReply { session_id, .. }
        | ClientMsg::UserReply { session_id, .. }
        | ClientMsg::ObserveError { session_id, .. }
        | ClientMsg::Takeover { session_id }
        | ClientMsg::Stop { session_id } => Some(session_id),
        _ => None,
    }
}

async fn handle_client_msg(state: &Arc<AppState>, conn_id: u64, tx: &Outbound, msg: ClientMsg) {
    match msg {
        ClientMsg::Ping => {
            let _ = tx.send(ServerMsg::Pong);
        }
        ClientMsg::SessionCreate {
            goal,
            client,
            url,
            max_steps,
            client_ref,
        } => {
            let goal = goal.trim().to_string();
            if goal.is_empty() {
                let _ = tx.send(ServerMsg::Error {
                    session_id: None,
                    message: "goal khaali hai".into(),
                });
                return;
            }
            if !state.router.is_configured() {
                let _ = tx.send(ServerMsg::Error {
                    session_id: None,
                    message: "Koi LLM API key configured nahi — backend/.env mein NVIDIA_API_KEY / INFERWAY_API_KEY / CUSTOM_* daalo aur daemon restart karo.".into(),
                });
                return;
            }
            let max_steps = max_steps
                .unwrap_or(state.settings.default_max_steps)
                .clamp(1, 100);
            match start_session(
                state,
                conn_id,
                tx.clone(),
                goal.clone(),
                client,
                url,
                max_steps,
            )
            .await
            {
                Ok(id) => {
                    let _ = tx.send(ServerMsg::SessionCreated {
                        session_id: id,
                        goal,
                        max_steps,
                        client_ref,
                    });
                }
                Err(e) => {
                    let _ = tx.send(ServerMsg::Error {
                        session_id: None,
                        message: format!("session create failed: {e}"),
                    });
                }
            }
        }
        ClientMsg::SessionAttach { session_id } => {
            let shared = state.sessions.lock().unwrap().get(&session_id).cloned();
            match shared {
                Some(s) => {
                    *s.outbound.lock().unwrap() = Some((conn_id, tx.clone()));
                    *s.disconnected_at.lock().unwrap() = None;
                    if let Some(st) = s.last_status.lock().unwrap().clone() {
                        let _ = tx.send(st);
                    }
                    if let Some(p) = s.pending.lock().unwrap().clone() {
                        let _ = tx.send(p);
                    }
                }
                None => {
                    let _ = tx.send(ServerMsg::Error {
                        session_id: Some(session_id),
                        message: "session not running".into(),
                    });
                }
            }
        }
        other => {
            let Some(sid) = session_id_of(&other).map(str::to_string) else {
                return;
            };
            let shared = state.sessions.lock().unwrap().get(&sid).cloned();
            match shared {
                Some(s) => {
                    let _ = s.inbound.send(other);
                }
                None => {
                    let _ = tx.send(ServerMsg::Error {
                        session_id: Some(sid),
                        message: "session not running".into(),
                    });
                }
            }
        }
    }
}

pub async fn start_session(
    state: &Arc<AppState>,
    conn_id: u64,
    tx: Outbound,
    goal: String,
    client: ClientKind,
    url: Option<String>,
    max_steps: u32,
) -> anyhow::Result<String> {
    let id = uuid::Uuid::new_v4().to_string();
    state
        .store
        .create_session(&id, client.as_str(), &goal, url.as_deref(), max_steps)
        .await?;
    let (in_tx, in_rx) = mpsc::unbounded_channel();
    let shared = Arc::new(SessionShared {
        inbound: in_tx,
        outbound: Mutex::new(Some((conn_id, tx))),
        disconnected_at: Mutex::new(None),
        pending: Mutex::new(None),
        last_status: Mutex::new(None),
    });
    state
        .sessions
        .lock()
        .unwrap()
        .insert(id.clone(), shared.clone());

    let grants = Grants::with_persisted(state.store.grants().await.unwrap_or_default());
    let (blocklist, _) = state.store.blocklist().await.unwrap_or_default();
    let cfg = AgentConfig {
        max_steps,
        token_budget: state.settings.token_budget,
        fast_token_limit: state.settings.router.fast_token_limit,
        blocklist,
        vision_min_conf: state.settings.vision_min_conf,
        cloud_vision_on_sensitive: state.settings.cloud_vision_on_sensitive,
        ..Default::default()
    };
    let st = state.clone();
    let sid = id.clone();
    tokio::spawn(async move {
        let info = SessionInfo {
            id: sid.clone(),
            goal,
            client,
        };
        let mut driver = WsDriver {
            session_id: sid.clone(),
            shared: shared.clone(),
            inbound: in_rx,
            max_steps,
        };
        let agent = Agent {
            cfg: &cfg,
            llm: st.router.as_ref(),
            ocr: st.ocr.as_deref(),
            ledger: &st.store,
        };
        let out = agent.run(&info, grants, &mut driver).await;
        tracing::info!(session = %sid, status = ?out.status, steps = out.steps_used, tokens = out.tokens_used, "session finished");
        shared.send(ServerMsg::SessionDone {
            session_id: sid.clone(),
            status: out.status,
            summary: out.summary,
            steps_used: out.steps_used,
            duration_ms: out.duration_ms,
        });
        st.sessions.lock().unwrap().remove(&sid);
    });
    Ok(id)
}

pub struct WsDriver {
    session_id: String,
    shared: Arc<SessionShared>,
    inbound: mpsc::UnboundedReceiver<ClientMsg>,
    max_steps: u32,
}

impl WsDriver {
    /// Send `msg`, then wait for the matching reply. Takeover / Stop arriving
    /// meanwhile abort the session. `timeout: None` = HOLD forever (approvals).
    async fn request<T>(
        &mut self,
        msg: ServerMsg,
        timeout: Option<Duration>,
        mut matcher: impl FnMut(ClientMsg) -> Option<Result<T, DriverError>>,
    ) -> Result<T, DriverError> {
        *self.shared.pending.lock().unwrap() = Some(msg.clone());
        self.shared.send(msg);
        let started = Instant::now();
        let res = loop {
            let tick = tokio::time::sleep(Duration::from_secs(2));
            tokio::select! {
                m = self.inbound.recv() => match m {
                    None => break Err(DriverError::Disconnected),
                    Some(ClientMsg::Takeover { .. }) => break Err(DriverError::TakenOver),
                    Some(ClientMsg::Stop { .. }) => break Err(DriverError::Stopped),
                    Some(m) => {
                        if let Some(r) = matcher(m) {
                            break r;
                        }
                    }
                },
                _ = tick => {
                    let gone = *self.shared.disconnected_at.lock().unwrap();
                    if let Some(t) = gone {
                        if t.elapsed() > RECONNECT_GRACE {
                            break Err(DriverError::Disconnected);
                        }
                    } else if let Some(limit) = timeout {
                        if started.elapsed() > limit {
                            break Err(DriverError::Other("Browser ne jawab nahi diya (timeout).".into()));
                        }
                    }
                }
            }
        };
        *self.shared.pending.lock().unwrap() = None;
        res
    }

    fn rid() -> String {
        uuid::Uuid::new_v4().to_string()
    }
}

#[async_trait]
impl Driver for WsDriver {
    async fn observe_dom(&mut self) -> Result<DomSnapshot, DriverError> {
        let rid = Self::rid();
        let msg = ServerMsg::ObserveRequest {
            session_id: self.session_id.clone(),
            request_id: rid.clone(),
            mode: ObserveMode::Dom,
        };
        self.request(msg, Some(COMMAND_TIMEOUT), |m| match m {
            ClientMsg::ObserveDom {
                request_id,
                snapshot,
                ..
            } if request_id == rid => Some(Ok(snapshot)),
            ClientMsg::ObserveError {
                request_id,
                message,
                ..
            } if request_id == rid => Some(Ok(DomSnapshot {
                url: String::new(),
                title: String::new(),
                text: format!(
                    "(page content not accessible: {message}; navigate to a normal web page)"
                ),
                ..Default::default()
            })),
            _ => None,
        })
        .await
    }

    async fn observe_vision(&mut self) -> Result<Screenshot, DriverError> {
        let rid = Self::rid();
        let msg = ServerMsg::ObserveRequest {
            session_id: self.session_id.clone(),
            request_id: rid.clone(),
            mode: ObserveMode::Vision,
        };
        self.request(msg, Some(COMMAND_TIMEOUT), |m| match m {
            ClientMsg::ObserveVision {
                request_id,
                screenshot,
                ..
            } if request_id == rid => Some(Ok(screenshot)),
            ClientMsg::ObserveError {
                request_id,
                message,
                ..
            } if request_id == rid => Some(Err(DriverError::Other(format!(
                "screenshot failed: {message}"
            )))),
            _ => None,
        })
        .await
    }

    async fn act(
        &mut self,
        step_id: &str,
        seq: u32,
        action: &Action,
        description: &str,
    ) -> Result<StepResult, DriverError> {
        let msg = ServerMsg::Action {
            session_id: self.session_id.clone(),
            step_id: step_id.to_string(),
            seq,
            action: action.clone(),
            description: description.to_string(),
        };
        let sid = step_id.to_string();
        self.request(msg, Some(COMMAND_TIMEOUT), |m| match m {
            ClientMsg::StepResult {
                step_id, result, ..
            } if step_id == sid => Some(Ok(result)),
            _ => None,
        })
        .await
    }

    async fn request_approval(
        &mut self,
        req: &ApprovalRequest,
    ) -> Result<ApprovalDecision, DriverError> {
        let msg = ServerMsg::ApprovalRequest {
            session_id: self.session_id.clone(),
            request: req.clone(),
        };
        let sid = req.step_id.clone();
        self.request(msg, None, |m| match m {
            ClientMsg::ApprovalReply {
                step_id, decision, ..
            } if step_id == sid => Some(Ok(decision)),
            _ => None,
        })
        .await
    }

    async fn ask_user(&mut self, question: &str) -> Result<String, DriverError> {
        let rid = Self::rid();
        let msg = ServerMsg::UserQuestion {
            session_id: self.session_id.clone(),
            request_id: rid.clone(),
            question: question.to_string(),
        };
        self.request(msg, None, |m| match m {
            ClientMsg::UserReply {
                request_id, text, ..
            } if request_id == rid => Some(Ok(text)),
            _ => None,
        })
        .await
    }

    async fn status(&mut self, status: SessionStatus, message: &str, step: u32, max_steps: u32) {
        let msg = ServerMsg::SessionStatus {
            session_id: self.session_id.clone(),
            status,
            message: message.to_string(),
            step,
            max_steps: if max_steps == 0 {
                self.max_steps
            } else {
                max_steps
            },
        };
        *self.shared.last_status.lock().unwrap() = Some(msg.clone());
        self.shared.send(msg);
    }

    async fn log(&mut self, seq: u32, text: &str, state: &str) {
        self.shared.send(ServerMsg::StepLog {
            session_id: self.session_id.clone(),
            seq,
            text: text.to_string(),
            state: state.to_string(),
        });
    }
}
