//! The agent loop (Part 3 §2): observe -> plan -> approval gate -> act ->
//! verify -> repeat, with DOM first and vision (C1 local OCR, then C2 cloud
//! VLM) as fallback. Transport-agnostic: the daemon implements [`Driver`]
//! over a WebSocket, tests implement it in memory.

use crate::llm::{ChatMessage, LlmClient, LlmError, LlmRequest, Tier};
use crate::policy::{classify, host_blocked, Grant, Grants, LoopGuard};
use crate::prompt::{parse_decision, parse_vision, DecisionKind, SYSTEM_PROMPT, VISION_PROMPT};
use crate::protocol::{
    truncate, Action, ApprovalCategory, ApprovalDecision, ApprovalRequest, ClientKind, DomSnapshot,
    Screenshot, SessionStatus, StepResult,
};
use crate::redact::redact_snapshot;
use crate::toon::{encode_snapshot, estimate_tokens};
use crate::vision::{label_from_target, match_label, LabelMatch, LocalOcr};
use async_trait::async_trait;
use base64::Engine;
use std::time::{Duration, Instant};

#[derive(Debug, thiserror::Error)]
pub enum DriverError {
    #[error("user took over")]
    TakenOver,
    #[error("stopped by user")]
    Stopped,
    #[error("client disconnected")]
    Disconnected,
    #[error("{0}")]
    Other(String),
}

/// What the agent needs from a client (extension tab / Android WebView).
#[async_trait]
pub trait Driver: Send {
    async fn observe_dom(&mut self) -> Result<DomSnapshot, DriverError>;
    async fn observe_vision(&mut self) -> Result<Screenshot, DriverError>;
    async fn act(
        &mut self,
        step_id: &str,
        seq: u32,
        action: &Action,
        description: &str,
    ) -> Result<StepResult, DriverError>;
    /// Must HOLD until the user answers (no auto-approve on timeout).
    async fn request_approval(
        &mut self,
        req: &ApprovalRequest,
    ) -> Result<ApprovalDecision, DriverError>;
    async fn ask_user(&mut self, question: &str) -> Result<String, DriverError>;
    async fn status(&mut self, status: SessionStatus, message: &str, step: u32, max_steps: u32);
    async fn log(&mut self, seq: u32, text: &str, state: &str);
}

#[derive(Debug, Clone, Default)]
pub struct StepRecord {
    pub step_id: String,
    pub seq: u32,
    pub action: String,
    pub target_ref: Option<String>,
    pub description: String,
    pub thought: String,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub key_label: Option<String>,
    pub tokens: u32,
    pub approval: String,
    pub ok: bool,
    pub result: String,
    pub screenshot: Option<String>,
    pub url: String,
}

/// Append-only step ledger + local storage (SQLite on both platforms).
#[async_trait]
pub trait Ledger: Send + Sync {
    async fn append_step(&self, session_id: &str, rec: &StepRecord);
    /// Persist a screenshot locally; returns the relative path.
    async fn save_screenshot(
        &self,
        session_id: &str,
        seq: u32,
        shot: &Screenshot,
    ) -> Option<String>;
    async fn update_session(&self, session_id: &str, update: &SessionUpdate);
    async fn save_grant(&self, grant: &Grant);
}

#[derive(Debug, Clone)]
pub struct SessionUpdate {
    pub status: SessionStatus,
    pub steps_used: u32,
    pub tokens_used: u32,
    pub summary: Option<String>,
    pub site_host: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AgentConfig {
    pub max_steps: u32,
    pub token_budget: u32,
    pub max_elements: usize,
    pub max_text: usize,
    pub fast_token_limit: usize,
    pub blocklist: Vec<String>,
    pub vision_min_conf: f64,
    /// Allow sending screenshots of login/payment pages to a cloud VLM.
    /// Default false (doc §7 rule 6).
    pub cloud_vision_on_sensitive: bool,
    pub history_window: usize,
}

impl Default for AgentConfig {
    fn default() -> Self {
        Self {
            max_steps: 30,
            token_budget: 200_000,
            max_elements: 150,
            max_text: 2500,
            fast_token_limit: 2500,
            blocklist: crate::policy::DEFAULT_BLOCKLIST
                .iter()
                .map(|s| s.to_string())
                .collect(),
            vision_min_conf: 0.6,
            cloud_vision_on_sensitive: false,
            history_window: 15,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SessionInfo {
    pub id: String,
    pub goal: String,
    pub client: ClientKind,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub status: SessionStatus,
    pub summary: String,
    pub steps_used: u32,
    pub tokens_used: u32,
    pub duration_ms: u64,
}

pub struct Agent<'a> {
    pub cfg: &'a AgentConfig,
    pub llm: &'a dyn LlmClient,
    pub ocr: Option<&'a dyn LocalOcr>,
    pub ledger: &'a dyn Ledger,
}

struct LoopState {
    seq: u32,
    tokens: u32,
    history: Vec<String>,
    dom_failures: u32,
    vision_failures: u32,
    parse_failures: u32,
    llm_calls: u32,
    host: String,
    grants: Grants,
    guard: LoopGuard,
}

enum Flow {
    Continue,
    Finish(SessionStatus, String),
}

impl Agent<'_> {
    pub async fn run(
        &self,
        session: &SessionInfo,
        grants: Grants,
        driver: &mut dyn Driver,
    ) -> Outcome {
        let t0 = Instant::now();
        let mut st = LoopState {
            seq: 0,
            tokens: 0,
            history: Vec::new(),
            dom_failures: 0,
            vision_failures: 0,
            parse_failures: 0,
            llm_calls: 0,
            host: String::new(),
            grants,
            guard: LoopGuard::default(),
        };
        let (status, summary) = match self.run_inner(session, &mut st, driver).await {
            Ok((s, m)) => (s, m),
            Err(DriverError::TakenOver) => (
                SessionStatus::TakenOver,
                "Aapne control le liya (takeover).".to_string(),
            ),
            Err(DriverError::Stopped) => {
                (SessionStatus::Stopped, "Task aapne rok diya.".to_string())
            }
            Err(DriverError::Disconnected) => (
                SessionStatus::Failed,
                "Browser se connection toot gaya.".to_string(),
            ),
            Err(DriverError::Other(e)) => (SessionStatus::Failed, e),
        };
        let out = Outcome {
            status,
            summary,
            steps_used: st.seq,
            tokens_used: st.tokens,
            duration_ms: t0.elapsed().as_millis() as u64,
        };
        self.ledger
            .update_session(
                &session.id,
                &SessionUpdate {
                    status: out.status,
                    steps_used: out.steps_used,
                    tokens_used: out.tokens_used,
                    summary: Some(out.summary.clone()),
                    site_host: (!st.host.is_empty()).then(|| st.host.clone()),
                },
            )
            .await;
        driver
            .status(out.status, &out.summary, out.steps_used, self.cfg.max_steps)
            .await;
        out
    }

    async fn run_inner(
        &self,
        session: &SessionInfo,
        st: &mut LoopState,
        driver: &mut dyn Driver,
    ) -> Result<(SessionStatus, String), DriverError> {
        let max = self.cfg.max_steps;
        loop {
            if st.seq >= max {
                return Ok((
                    SessionStatus::Failed,
                    format!("Max steps ({max}) poore ho gaye — task adhoora reh gaya."),
                ));
            }
            if st.tokens >= self.cfg.token_budget {
                return Ok((
                    SessionStatus::Failed,
                    "Token budget khatam ho gaya.".to_string(),
                ));
            }
            if st.llm_calls > max * 2 + 5 {
                return Ok((
                    SessionStatus::Failed,
                    "Model se sahi jawab nahi mil raha.".to_string(),
                ));
            }
            driver
                .status(SessionStatus::Running, "Page dekh raha hai…", st.seq, max)
                .await;
            let mut snap = driver.observe_dom().await?;
            redact_snapshot(&mut snap);
            st.host = snap.host();
            if let Some(p) = host_blocked(&st.host, &self.cfg.blocklist) {
                return Ok((
                    SessionStatus::TakenOver,
                    format!(
                        "{} sensitive list mein hai ({p}) — agent yahan kaam nahi karega, khud karo.",
                        st.host
                    ),
                ));
            }

            let toon = encode_snapshot(&snap, self.cfg.max_elements, self.cfg.max_text);
            let hist = if st.history.is_empty() {
                "(none yet)".to_string()
            } else {
                let start = st.history.len().saturating_sub(self.cfg.history_window);
                st.history[start..].join("\n")
            };
            let mut hint = String::new();
            if st.dom_failures >= 2 {
                hint.push_str("NOTE: element actions failed repeatedly; consider the 'vision' action with a precise target.\n");
            }
            let user = format!(
                "GOAL: {}\n\nHISTORY:\n{}\n\n{}PAGE:\n{}",
                session.goal, hist, hint, toon
            );
            let est = estimate_tokens(&user) + estimate_tokens(SYSTEM_PROMPT);
            let struggling = st.dom_failures > 0 || st.parse_failures > 0;
            let tier = if struggling || est > self.cfg.fast_token_limit {
                Tier::Deep
            } else {
                Tier::Fast
            };
            driver
                .status(SessionStatus::Running, "Soch raha hai…", st.seq, max)
                .await;
            let resp = match self
                .complete(
                    driver,
                    st,
                    LlmRequest {
                        tier,
                        messages: vec![ChatMessage::system(SYSTEM_PROMPT), ChatMessage::user(user)],
                        json_mode: true,
                        max_tokens: None,
                    },
                )
                .await
            {
                Ok(r) => r,
                Err(msg) => return Ok((SessionStatus::Failed, msg)),
            };
            let decision = match parse_decision(&resp.content) {
                Ok(d) => {
                    st.parse_failures = 0;
                    d
                }
                Err(e) => {
                    st.parse_failures += 1;
                    tracing::warn!(error = %e, "unparseable model reply");
                    if st.parse_failures >= 3 {
                        return Ok((
                            SessionStatus::Failed,
                            format!("Model ka jawab samajh nahi aaya: {e}"),
                        ));
                    }
                    st.history.push(format!(
                        "(your previous reply was invalid: {e}; reply with valid JSON)"
                    ));
                    continue;
                }
            };
            let status_msg = if decision.status.is_empty() {
                "Kaam kar raha hai…".to_string()
            } else {
                decision.status.clone()
            };
            driver
                .status(SessionStatus::Running, &status_msg, st.seq, max)
                .await;

            let flow = match decision.kind.clone() {
                DecisionKind::Done { summary } => {
                    Flow::Finish(SessionStatus::Done, non_empty(summary, "Task complete."))
                }
                DecisionKind::Fail { reason } => Flow::Finish(
                    SessionStatus::Failed,
                    non_empty(reason, "Agent aage nahi badh paya."),
                ),
                DecisionKind::AskUser { question } => {
                    st.seq += 1;
                    driver
                        .status(SessionStatus::WaitingUser, &question, st.seq, max)
                        .await;
                    driver
                        .log(st.seq, &format!("Sawal: {question}"), "waiting")
                        .await;
                    let answer = driver.ask_user(&question).await?;
                    driver
                        .log(st.seq, &format!("Sawal: {question}"), "done")
                        .await;
                    st.history.push(format!(
                        "{}. ASK_USER \"{}\" -> user answered: \"{}\"",
                        st.seq, question, answer
                    ));
                    self.ledger
                        .append_step(
                            &session.id,
                            &StepRecord {
                                step_id: uuid::Uuid::new_v4().to_string(),
                                seq: st.seq,
                                action: "ASK_USER".into(),
                                description: question,
                                thought: decision.thought.clone(),
                                provider: Some(resp.provider.clone()),
                                model: Some(resp.model.clone()),
                                key_label: Some(resp.key_label.clone()),
                                tokens: resp.tokens,
                                approval: "NOT_REQUIRED".into(),
                                ok: true,
                                result: "answered".into(),
                                url: snap.url.clone(),
                                ..Default::default()
                            },
                        )
                        .await;
                    Flow::Continue
                }
                DecisionKind::Vision { target } => {
                    match self.vision(session, st, driver, &snap, &target).await? {
                        Some((action, sens, shot_path)) => {
                            st.vision_failures = 0;
                            let sens = sens.or(decision.sensitive);
                            self.execute(
                                session,
                                st,
                                driver,
                                &snap,
                                action,
                                sens,
                                &decision.thought,
                                &resp,
                                shot_path,
                            )
                            .await?
                        }
                        None => {
                            st.vision_failures += 1;
                            st.history
                                .push(format!("(vision could not locate \"{target}\" on screen)"));
                            if st.vision_failures >= 2 {
                                Flow::Finish(
                                    SessionStatus::TakenOver,
                                    format!(
                                        "Screen par \"{}\" nahi mila — khud karo (takeover).",
                                        truncate(&target, 60)
                                    ),
                                )
                            } else {
                                Flow::Continue
                            }
                        }
                    }
                }
                DecisionKind::Act(action) => {
                    if let Some(r) = action.target_ref() {
                        if snap.find(r).is_none() {
                            st.dom_failures += 1;
                            st.history
                                .push(format!("(ref {r} does not exist on the current page)"));
                            continue;
                        }
                    }
                    self.execute(
                        session,
                        st,
                        driver,
                        &snap,
                        action,
                        decision.sensitive,
                        &decision.thought,
                        &resp,
                        None,
                    )
                    .await?
                }
            };
            if let Flow::Finish(s, m) = flow {
                return Ok((s, m));
            }
        }
    }

    /// LLM call with rate-limit pause/escalation. Err(msg) = give up.
    async fn complete(
        &self,
        driver: &mut dyn Driver,
        st: &mut LoopState,
        mut req: LlmRequest,
    ) -> Result<crate::llm::LlmResponse, String> {
        let mut waits = 0;
        let mut escalated = false;
        loop {
            st.llm_calls += 1;
            match self.llm.complete(req.clone()).await {
                Ok(r) => {
                    st.tokens += if r.tokens > 0 {
                        r.tokens
                    } else {
                        req.messages
                            .iter()
                            .map(|m| estimate_tokens(&m.content.to_string()) as u32)
                            .sum::<u32>()
                            + estimate_tokens(&r.content) as u32
                    };
                    return Ok(r);
                }
                Err(LlmError::AllCoolingDown(secs)) if waits < 3 => {
                    waits += 1;
                    let secs = secs.clamp(2, 60);
                    driver
                        .status(
                            SessionStatus::Running,
                            &format!("Saari API keys rate-limited — {secs}s ruk raha hai…"),
                            st.seq,
                            self.cfg.max_steps,
                        )
                        .await;
                    tokio::time::sleep(Duration::from_secs(secs)).await;
                }
                Err(LlmError::Failed(e)) if !escalated && req.tier == Tier::Fast => {
                    tracing::warn!(error = %e, "fast tier failed, escalating to deep");
                    escalated = true;
                    req.tier = Tier::Deep;
                }
                Err(e) => return Err(e.to_string()),
            }
        }
    }

    /// Vision fallback: C1 local OCR first, then C2 cloud VLM.
    async fn vision(
        &self,
        session: &SessionInfo,
        st: &mut LoopState,
        driver: &mut dyn Driver,
        snap: &DomSnapshot,
        target: &str,
    ) -> Result<Option<(Action, Option<ApprovalCategory>, Option<String>)>, DriverError> {
        driver
            .status(
                SessionStatus::Running,
                "Screen dekh raha hai (vision)…",
                st.seq,
                self.cfg.max_steps,
            )
            .await;
        let shot = driver.observe_vision().await?;
        let path = self
            .ledger
            .save_screenshot(&session.id, st.seq + 1, &shot)
            .await;
        let dpr = if shot.dpr > 0.0 { shot.dpr } else { 1.0 };

        // C1: local OCR label match.
        if let Some(ocr) = self.ocr {
            let label = label_from_target(target);
            if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(&shot.data_base64) {
                match ocr.ocr(&shot.mime, bytes).await {
                    Ok(boxes) => match match_label(&boxes, &label, self.cfg.vision_min_conf) {
                        LabelMatch::Hit { x, y, text } => {
                            tracing::info!(%text, x, y, "C1 local vision hit");
                            return Ok(Some((
                                Action::VisionClick {
                                    x: x / dpr,
                                    y: y / dpr,
                                },
                                None,
                                path,
                            )));
                        }
                        LabelMatch::Ambiguous(n) => {
                            tracing::info!(n, "C1 ambiguous label, trying C2")
                        }
                        LabelMatch::None => tracing::info!("C1 no match, trying C2"),
                    },
                    Err(e) => tracing::warn!(error = %e, "C1 local OCR unavailable"),
                }
            }
        }

        // C2: cloud VLM — never for login/payment pages unless allowed.
        if snap.sensitive_page && !self.cfg.cloud_vision_on_sensitive {
            st.history.push(
                "(cloud vision skipped: login/payment page screenshots never leave the device)"
                    .into(),
            );
            return Ok(None);
        }
        let prompt = format!(
            "GOAL: {}\nTARGET: {}\nImage size: {}x{} pixels.",
            session.goal, target, shot.width, shot.height
        );
        let resp = match self
            .complete(
                driver,
                st,
                LlmRequest {
                    tier: Tier::Vision,
                    messages: vec![
                        ChatMessage::system(VISION_PROMPT),
                        ChatMessage::user_with_image(prompt, &shot.mime, &shot.data_base64),
                    ],
                    json_mode: true,
                    max_tokens: Some(300),
                },
            )
            .await
        {
            Ok(r) => r,
            Err(e) => {
                st.history.push(format!("(cloud vision unavailable: {e})"));
                return Ok(None);
            }
        };
        match parse_vision(&resp.content, shot.width, shot.height) {
            Ok(Some(hit)) => Ok(Some((
                Action::VisionClick {
                    x: hit.x / dpr,
                    y: hit.y / dpr,
                },
                hit.sensitive,
                path,
            ))),
            Ok(None) => Ok(None),
            Err(e) => {
                tracing::warn!(error = %e, "bad vision reply");
                Ok(None)
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn execute(
        &self,
        session: &SessionInfo,
        st: &mut LoopState,
        driver: &mut dyn Driver,
        snap: &DomSnapshot,
        action: Action,
        llm_flag: Option<ApprovalCategory>,
        thought: &str,
        resp: &crate::llm::LlmResponse,
        screenshot: Option<String>,
    ) -> Result<Flow, DriverError> {
        let max = self.cfg.max_steps;
        if let Action::Navigate { url } = &action {
            let h = crate::protocol::host_of(url);
            if let Some(p) = host_blocked(&h, &self.cfg.blocklist) {
                return Ok(Flow::Finish(
                    SessionStatus::TakenOver,
                    format!("{h} sensitive list mein hai ({p}) — wahan khud jao."),
                ));
            }
        }
        if st.guard.observe(&snap.url, &action) >= 3 {
            return Ok(Flow::Finish(
                SessionStatus::TakenOver,
                format!(
                    "Agent ek hi action ({}) baar baar kar raha tha — khud dekho.",
                    action.describe(Some(snap))
                ),
            ));
        }
        st.seq += 1;
        let seq = st.seq;
        let step_id = uuid::Uuid::new_v4().to_string();
        let desc = action.describe(Some(snap));
        let mut rec = StepRecord {
            step_id: step_id.clone(),
            seq,
            action: action.name().into(),
            target_ref: action.target_ref().map(str::to_string),
            description: desc.clone(),
            thought: thought.to_string(),
            provider: Some(resp.provider.clone()),
            model: Some(resp.model.clone()),
            key_label: Some(resp.key_label.clone()),
            tokens: resp.tokens,
            approval: "NOT_REQUIRED".into(),
            screenshot,
            url: snap.url.clone(),
            ..Default::default()
        };

        if let Some(cat) = classify(&action, Some(snap), llm_flag) {
            if st.grants.allows(cat, &st.host) {
                rec.approval = "AUTO_GRANTED".into();
            } else {
                driver
                    .status(SessionStatus::WaitingApproval, "Approval chahiye", seq, max)
                    .await;
                driver.log(seq, &desc, "approval").await;
                let preview = if thought.is_empty() {
                    format!("{desc} — {}", st.host)
                } else {
                    format!("{desc} — {}\n{}", st.host, truncate(thought, 200))
                };
                let decision = driver
                    .request_approval(&ApprovalRequest {
                        step_id: step_id.clone(),
                        category: cat,
                        host: st.host.clone(),
                        preview,
                        action: action.clone(),
                    })
                    .await?;
                if let Some(g) = st.grants.record(decision, cat, &st.host) {
                    self.ledger.save_grant(&g).await;
                }
                rec.approval = format!("{decision:?}").to_uppercase();
                if decision == ApprovalDecision::Deny {
                    rec.ok = false;
                    rec.result = "denied by user".into();
                    driver.log(seq, &desc, "denied").await;
                    st.history.push(format!(
                        "{seq}. {desc} -> DENIED by user (do not retry this)"
                    ));
                    self.ledger.append_step(&session.id, &rec).await;
                    return Ok(Flow::Continue);
                }
                driver
                    .status(SessionStatus::Running, "Approved — kar raha hai…", seq, max)
                    .await;
            }
        }

        driver.log(seq, &desc, "running").await;
        let result = driver.act(&step_id, seq, &action, &desc).await?;
        rec.ok = result.ok;
        rec.result = result.detail.clone().unwrap_or_else(|| {
            if result.ok {
                "ok".into()
            } else {
                "failed".into()
            }
        });
        driver
            .log(seq, &desc, if result.ok { "done" } else { "failed" })
            .await;
        st.history.push(format!(
            "{seq}. {desc} -> {}{}",
            if result.ok { "ok" } else { "FAILED" },
            result
                .detail
                .as_deref()
                .map(|d| format!(" ({})", truncate(d, 120)))
                .unwrap_or_default()
        ));
        if result.ok {
            st.dom_failures = 0;
        } else if action.target_ref().is_some() {
            st.dom_failures += 1;
        }
        self.ledger.append_step(&session.id, &rec).await;
        self.ledger
            .update_session(
                &session.id,
                &SessionUpdate {
                    status: SessionStatus::Running,
                    steps_used: st.seq,
                    tokens_used: st.tokens,
                    summary: None,
                    site_host: Some(st.host.clone()),
                },
            )
            .await;
        Ok(Flow::Continue)
    }
}

fn non_empty(s: String, d: &str) -> String {
    if s.trim().is_empty() {
        d.to_string()
    } else {
        s
    }
}
