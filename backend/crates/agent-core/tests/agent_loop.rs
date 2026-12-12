//! Spec cases for the agent loop, run against an in-memory driver and a
//! scripted LLM (see backend/spec/SPEC.md).

use agent_core::llm::{LlmClient, LlmError, LlmRequest, LlmResponse, Tier};
use agent_core::policy::Grant;
use agent_core::protocol::*;
use agent_core::vision::{LocalOcr, WordBox};
use agent_core::*;
use async_trait::async_trait;
use std::collections::VecDeque;
use std::sync::Mutex;

struct ScriptLlm {
    replies: Mutex<VecDeque<String>>,
    seen: Mutex<Vec<(Tier, String)>>,
}

impl ScriptLlm {
    fn new(r: &[&str]) -> Self {
        Self {
            replies: Mutex::new(r.iter().map(|s| s.to_string()).collect()),
            seen: Mutex::new(vec![]),
        }
    }
}

#[async_trait]
impl LlmClient for ScriptLlm {
    async fn complete(&self, req: LlmRequest) -> Result<LlmResponse, LlmError> {
        let text = req
            .messages
            .last()
            .map(|m| m.content.to_string())
            .unwrap_or_default();
        self.seen.lock().unwrap().push((req.tier, text));
        let c = self
            .replies
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| r#"{"action":"fail","summary":"script ended"}"#.into());
        Ok(LlmResponse {
            content: c,
            provider: "script".into(),
            model: "m".into(),
            key_label: "script#1".into(),
            tokens: 100,
            latency_ms: 1,
        })
    }
}

#[derive(Default)]
struct MemLedger {
    steps: Mutex<Vec<StepRecord>>,
    grants: Mutex<Vec<Grant>>,
    final_status: Mutex<Option<SessionStatus>>,
}

#[async_trait]
impl Ledger for MemLedger {
    async fn append_step(&self, _s: &str, rec: &StepRecord) {
        self.steps.lock().unwrap().push(rec.clone());
    }
    async fn save_screenshot(&self, _s: &str, seq: u32, _shot: &Screenshot) -> Option<String> {
        Some(format!("shot-{seq}.jpg"))
    }
    async fn update_session(&self, _s: &str, u: &SessionUpdate) {
        *self.final_status.lock().unwrap() = Some(u.status);
    }
    async fn save_grant(&self, g: &Grant) {
        self.grants.lock().unwrap().push(g.clone());
    }
}

struct FakeDriver {
    snap: DomSnapshot,
    acted: Vec<Action>,
    approvals: VecDeque<ApprovalDecision>,
    approvals_asked: u32,
    fail_refs: Vec<String>,
    answers: VecDeque<String>,
}

impl FakeDriver {
    fn new(snap: DomSnapshot) -> Self {
        Self {
            snap,
            acted: vec![],
            approvals: VecDeque::new(),
            approvals_asked: 0,
            fail_refs: vec![],
            answers: VecDeque::new(),
        }
    }
}

#[async_trait]
impl Driver for FakeDriver {
    async fn observe_dom(&mut self) -> Result<DomSnapshot, DriverError> {
        Ok(self.snap.clone())
    }
    async fn observe_vision(&mut self) -> Result<Screenshot, DriverError> {
        Ok(Screenshot {
            data_base64: "aGVsbG8=".into(),
            mime: "image/png".into(),
            width: 1600,
            height: 1200,
            dpr: 2.0,
        })
    }
    async fn act(
        &mut self,
        _id: &str,
        _seq: u32,
        a: &Action,
        _d: &str,
    ) -> Result<StepResult, DriverError> {
        self.acted.push(a.clone());
        let ok = !a
            .target_ref()
            .map(|r| self.fail_refs.iter().any(|f| f == r))
            .unwrap_or(false);
        Ok(StepResult {
            ok,
            detail: None,
            latency_ms: 1,
        })
    }
    async fn request_approval(
        &mut self,
        _r: &ApprovalRequest,
    ) -> Result<ApprovalDecision, DriverError> {
        self.approvals_asked += 1;
        self.approvals.pop_front().ok_or(DriverError::TakenOver)
    }
    async fn ask_user(&mut self, _q: &str) -> Result<String, DriverError> {
        self.answers.pop_front().ok_or(DriverError::Stopped)
    }
    async fn status(&mut self, _s: SessionStatus, _m: &str, _a: u32, _b: u32) {}
    async fn log(&mut self, _seq: u32, _t: &str, _s: &str) {}
}

fn form_page() -> DomSnapshot {
    let el = |r: &str, role: &str, name: &str, t: Option<&str>, v: Option<&str>| DomElement {
        r#ref: r.into(),
        role: role.into(),
        name: name.into(),
        tag: if role == "button" {
            "button".into()
        } else {
            "input".into()
        },
        input_type: t.map(Into::into),
        value: v.map(Into::into),
        in_view: true,
        ..Default::default()
    };
    DomSnapshot {
        url: "http://localhost:8787/demo/form".into(),
        title: "Demo form".into(),
        elements: vec![
            el("e1", "textbox", "Full name", None, None),
            el("e2", "textbox", "Email", Some("email"), None),
            el(
                "e3",
                "textbox",
                "Password",
                Some("password"),
                Some("hunter2"),
            ),
            el("e4", "button", "Register", Some("submit"), None),
        ],
        ..Default::default()
    }
}

fn session(goal: &str) -> SessionInfo {
    SessionInfo {
        id: "s1".into(),
        goal: goal.into(),
        client: ClientKind::Extension,
    }
}

async fn run(
    llm: &ScriptLlm,
    driver: &mut FakeDriver,
    ledger: &MemLedger,
    cfg: AgentConfig,
    ocr: Option<&dyn LocalOcr>,
) -> Outcome {
    let agent = Agent {
        cfg: &cfg,
        llm,
        ocr,
        ledger,
    };
    agent
        .run(&session("Register Sarvasva"), Default::default(), driver)
        .await
}

#[tokio::test]
async fn case_form_fill_with_approval() {
    let llm = ScriptLlm::new(&[
        r#"{"action":"type","ref":"e1","text":"Sarvasva"}"#,
        r#"{"action":"type","ref":"e2","text":"s@example.com"}"#,
        r#"{"action":"click","ref":"e4","sensitive":"SUBMIT"}"#,
        r#"{"action":"done","summary":"Registered"}"#,
    ]);
    let mut d = FakeDriver::new(form_page());
    d.approvals.push_back(ApprovalDecision::Once);
    let l = MemLedger::default();
    let out = run(&llm, &mut d, &l, AgentConfig::default(), None).await;
    assert_eq!(out.status, SessionStatus::Done);
    assert_eq!(out.summary, "Registered");
    assert_eq!(out.steps_used, 3);
    assert_eq!(d.approvals_asked, 1);
    assert_eq!(d.acted.len(), 3);
    let steps = l.steps.lock().unwrap();
    assert_eq!(steps[2].approval, "ONCE");
    // Password value never reached the LLM.
    for (_, p) in llm.seen.lock().unwrap().iter() {
        assert!(!p.contains("hunter2"), "password leaked into prompt");
        assert!(p.contains("[REDACTED:password]"));
    }
}

#[tokio::test]
async fn case_approval_deny_does_not_act() {
    let llm = ScriptLlm::new(&[
        r#"{"action":"click","ref":"e4"}"#,
        r#"{"action":"fail","summary":"user said no"}"#,
    ]);
    let mut d = FakeDriver::new(form_page());
    d.approvals.push_back(ApprovalDecision::Deny);
    let l = MemLedger::default();
    let out = run(&llm, &mut d, &l, AgentConfig::default(), None).await;
    assert_eq!(out.status, SessionStatus::Failed);
    assert!(d.acted.is_empty(), "denied action must not execute");
    assert_eq!(l.steps.lock().unwrap()[0].approval, "DENY");
    // The model was told about the denial.
    assert!(llm.seen.lock().unwrap()[1].1.contains("DENIED by user"));
}

#[tokio::test]
async fn case_approval_hold_then_takeover() {
    // No answer to approval -> driver returns TakenOver (client-side takeover).
    let llm = ScriptLlm::new(&[r#"{"action":"click","ref":"e4"}"#]);
    let mut d = FakeDriver::new(form_page());
    let l = MemLedger::default();
    let out = run(&llm, &mut d, &l, AgentConfig::default(), None).await;
    assert_eq!(out.status, SessionStatus::TakenOver);
    assert!(d.acted.is_empty());
}

#[tokio::test]
async fn case_task_grant_skips_second_prompt_and_site_grant_persists() {
    let llm = ScriptLlm::new(&[
        r#"{"action":"click","ref":"e4"}"#,
        r#"{"action":"click","ref":"e4"}"#,
        r#"{"action":"done","summary":"ok"}"#,
    ]);
    let mut d = FakeDriver::new(form_page());
    d.approvals.push_back(ApprovalDecision::Site);
    let l = MemLedger::default();
    let out = run(&llm, &mut d, &l, AgentConfig::default(), None).await;
    assert_eq!(out.status, SessionStatus::Done);
    assert_eq!(d.approvals_asked, 1);
    assert_eq!(l.steps.lock().unwrap()[1].approval, "AUTO_GRANTED");
    let g = l.grants.lock().unwrap();
    assert_eq!(g[0].host.as_deref(), Some("localhost"));
}

#[tokio::test]
async fn case_max_steps_stop() {
    let replies: Vec<String> = (0..10)
        .map(|i| {
            format!(
                r#"{{"action":"scroll","direction":"{}"}}"#,
                if i % 2 == 0 { "down" } else { "up" }
            )
        })
        .collect();
    let refs: Vec<&str> = replies.iter().map(String::as_str).collect();
    let llm = ScriptLlm::new(&refs);
    let mut d = FakeDriver::new(form_page());
    let l = MemLedger::default();
    let cfg = AgentConfig {
        max_steps: 4,
        ..Default::default()
    };
    let out = run(&llm, &mut d, &l, cfg, None).await;
    assert_eq!(out.status, SessionStatus::Failed);
    assert_eq!(out.steps_used, 4);
    assert!(out.summary.contains("Max steps"));
}

#[tokio::test]
async fn case_loop_guard_takeover() {
    let llm = ScriptLlm::new(&[
        r#"{"action":"click","ref":"e1"}"#,
        r#"{"action":"click","ref":"e1"}"#,
        r#"{"action":"click","ref":"e1"}"#,
    ]);
    let mut d = FakeDriver::new(form_page());
    let l = MemLedger::default();
    let out = run(&llm, &mut d, &l, AgentConfig::default(), None).await;
    assert_eq!(out.status, SessionStatus::TakenOver);
    assert_eq!(d.acted.len(), 2);
}

#[tokio::test]
async fn case_blocked_domain() {
    let llm = ScriptLlm::new(&[]);
    let mut page = form_page();
    page.url = "https://retail.onlinesbi.sbi/login".into();
    let mut d = FakeDriver::new(page);
    let l = MemLedger::default();
    let out = run(&llm, &mut d, &l, AgentConfig::default(), None).await;
    assert_eq!(out.status, SessionStatus::TakenOver);
    assert!(
        llm.seen.lock().unwrap().is_empty(),
        "blocked page must not reach LLM"
    );
}

#[tokio::test]
async fn case_invented_ref_and_dom_failures_escalate() {
    let llm = ScriptLlm::new(&[
        r#"{"action":"click","ref":"e99"}"#,
        r#"{"action":"click","ref":"e1"}"#,
        r#"{"action":"done","summary":"ok"}"#,
    ]);
    let mut d = FakeDriver::new(form_page());
    d.fail_refs.push("e1".into());
    let l = MemLedger::default();
    let out = run(&llm, &mut d, &l, AgentConfig::default(), None).await;
    assert_eq!(out.status, SessionStatus::Done);
    let seen = llm.seen.lock().unwrap();
    assert_eq!(seen[0].0, Tier::Fast);
    assert_eq!(seen[1].0, Tier::Deep, "struggling -> deep tier");
    assert!(seen[1].1.contains("e99 does not exist"));
}

struct FakeOcr;
#[async_trait]
impl LocalOcr for FakeOcr {
    async fn ocr(&self, _m: &str, _b: Vec<u8>) -> Result<Vec<WordBox>, String> {
        Ok(vec![WordBox {
            text: "Play".into(),
            bbox: [200.0, 100.0, 300.0, 140.0],
            confidence: 0.9,
        }])
    }
}

#[tokio::test]
async fn case_vision_c1_local_click_scaled_by_dpr() {
    let llm = ScriptLlm::new(&[
        r#"{"action":"vision","target":"the \"Play\" button on the canvas"}"#,
        r#"{"action":"done","summary":"played"}"#,
    ]);
    let mut d = FakeDriver::new(form_page());
    let l = MemLedger::default();
    let ocr = FakeOcr;
    let out = run(&llm, &mut d, &l, AgentConfig::default(), Some(&ocr)).await;
    assert_eq!(out.status, SessionStatus::Done);
    assert_eq!(d.acted, vec![Action::VisionClick { x: 125.0, y: 60.0 }]);
    assert_eq!(
        llm.seen.lock().unwrap().len(),
        2,
        "C1 hit must not call the VLM"
    );
    assert_eq!(
        l.steps.lock().unwrap()[0].screenshot.as_deref(),
        Some("shot-1.jpg")
    );
}

#[tokio::test]
async fn case_vision_c2_cloud() {
    let llm = ScriptLlm::new(&[
        r#"{"action":"vision","target":"red heart icon"}"#,
        r#"{"found":true,"x":800,"y":600,"label":""}"#,
        r#"{"action":"done","summary":"liked"}"#,
    ]);
    let mut d = FakeDriver::new(form_page());
    let l = MemLedger::default();
    let out = run(&llm, &mut d, &l, AgentConfig::default(), None).await;
    assert_eq!(out.status, SessionStatus::Done);
    assert_eq!(d.acted, vec![Action::VisionClick { x: 400.0, y: 300.0 }]);
    assert_eq!(llm.seen.lock().unwrap()[1].0, Tier::Vision);
}

#[tokio::test]
async fn case_sensitive_page_never_goes_to_cloud_vision() {
    let llm = ScriptLlm::new(&[
        r#"{"action":"vision","target":"icon"}"#,
        r#"{"action":"vision","target":"icon"}"#,
    ]);
    let mut page = form_page();
    page.sensitive_page = true;
    let mut d = FakeDriver::new(page);
    let l = MemLedger::default();
    let out = run(&llm, &mut d, &l, AgentConfig::default(), None).await;
    assert_eq!(out.status, SessionStatus::TakenOver);
    assert!(llm
        .seen
        .lock()
        .unwrap()
        .iter()
        .all(|(t, _)| *t != Tier::Vision));
}

#[tokio::test]
async fn case_ask_user() {
    let llm = ScriptLlm::new(&[
        r#"{"action":"ask_user","question":"Kaunsa email?"}"#,
        r#"{"action":"type","ref":"e2","text":"a@b.c"}"#,
        r#"{"action":"done","summary":"ok"}"#,
    ]);
    let mut d = FakeDriver::new(form_page());
    d.answers.push_back("a@b.c".into());
    let l = MemLedger::default();
    let out = run(&llm, &mut d, &l, AgentConfig::default(), None).await;
    assert_eq!(out.status, SessionStatus::Done);
    assert!(llm.seen.lock().unwrap()[1].1.contains("user answered"));
}

#[tokio::test]
async fn case_invalid_json_recovers() {
    let llm = ScriptLlm::new(&[
        "I think we should click",
        r#"{"action":"done","summary":"ok"}"#,
    ]);
    let mut d = FakeDriver::new(form_page());
    let l = MemLedger::default();
    let out = run(&llm, &mut d, &l, AgentConfig::default(), None).await;
    assert_eq!(out.status, SessionStatus::Done);
    assert_eq!(*l.final_status.lock().unwrap(), Some(SessionStatus::Done));
}
