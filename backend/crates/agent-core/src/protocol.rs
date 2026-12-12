//! Shared wire protocol (Part 3 §6 + Part 5 data dictionary).
//!
//! The same JSON contract is used by the extension (over the daemon WebSocket)
//! and mirrored in Kotlin by the standalone Android app.

use serde::{Deserialize, Serialize};

/// Which client is driving the browser.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "UPPERCASE")]
pub enum ClientKind {
    Extension,
    Android,
}

impl ClientKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ClientKind::Extension => "EXTENSION",
            ClientKind::Android => "ANDROID",
        }
    }
}

/// One interactive element of a page, as extracted by the client.
/// `value` is already redacted client-side for password / OTP / card fields.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DomElement {
    pub r#ref: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub tag: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub href: Option<String>,
    #[serde(default)]
    pub checked: bool,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default = "default_true")]
    pub in_view: bool,
    /// [x, y, width, height] in CSS pixels relative to the viewport.
    #[serde(default)]
    pub bbox: [f64; 4],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<String>>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Viewport {
    #[serde(default)]
    pub width: f64,
    #[serde(default)]
    pub height: f64,
    #[serde(default = "one")]
    pub dpr: f64,
    #[serde(default)]
    pub scroll_y: f64,
    #[serde(default)]
    pub scroll_height: f64,
}

fn one() -> f64 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DomSnapshot {
    pub url: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub viewport: Viewport,
    #[serde(default)]
    pub elements: Vec<DomElement>,
    /// Visible text excerpt of the page (capped client-side).
    #[serde(default)]
    pub text: String,
    /// Set by the client when the page is a login / payment page (password or
    /// card inputs present). Screenshots of such pages never go to a cloud VLM.
    #[serde(default)]
    pub sensitive_page: bool,
}

impl DomSnapshot {
    pub fn find(&self, r: &str) -> Option<&DomElement> {
        self.elements.iter().find(|e| e.r#ref == r)
    }

    pub fn host(&self) -> String {
        host_of(&self.url)
    }
}

/// Extract the host part of a URL without pulling in a URL crate.
pub fn host_of(url: &str) -> String {
    let Some(rest) = url.split("://").nth(1) else {
        return String::new();
    };
    let host_port = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host_port.rsplit('@').next().unwrap_or(host_port);
    host.split(':').next().unwrap_or("").to_ascii_lowercase()
}

/// A screenshot captured by the client (JPEG/PNG, base64).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Screenshot {
    pub data_base64: String,
    #[serde(default = "jpeg")]
    pub mime: String,
    /// Pixel size of the image.
    pub width: u32,
    pub height: u32,
    /// Device pixel ratio: image px / CSS px.
    #[serde(default = "one")]
    pub dpr: f64,
}

fn jpeg() -> String {
    "image/jpeg".into()
}

/// Concrete browser action the client executes.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Action {
    Click {
        r#ref: String,
    },
    Type {
        r#ref: String,
        text: String,
        #[serde(default)]
        submit: bool,
    },
    Select {
        r#ref: String,
        value: String,
    },
    Scroll {
        direction: ScrollDirection,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        r#ref: Option<String>,
    },
    Navigate {
        url: String,
    },
    /// Coordinates in CSS pixels of the viewport.
    VisionClick {
        x: f64,
        y: f64,
    },
    Key {
        key: String,
    },
    Back,
    Wait {
        ms: u64,
    },
}

impl Action {
    pub fn name(&self) -> &'static str {
        match self {
            Action::Click { .. } => "CLICK",
            Action::Type { .. } => "TYPE",
            Action::Select { .. } => "SELECT",
            Action::Scroll { .. } => "SCROLL",
            Action::Navigate { .. } => "NAVIGATE",
            Action::VisionClick { .. } => "VISION_CLICK",
            Action::Key { .. } => "KEY",
            Action::Back => "BACK",
            Action::Wait { .. } => "WAIT",
        }
    }

    pub fn target_ref(&self) -> Option<&str> {
        match self {
            Action::Click { r#ref } | Action::Type { r#ref, .. } | Action::Select { r#ref, .. } => {
                Some(r#ref)
            }
            Action::Scroll { r#ref, .. } => r#ref.as_deref(),
            _ => None,
        }
    }

    /// Stable signature used by the loop guard (same action 3x -> takeover).
    pub fn signature(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// Human readable one-liner (Hinglish UI copy lives in the clients).
    pub fn describe(&self, snap: Option<&DomSnapshot>) -> String {
        let label = |r: &str| {
            snap.and_then(|s| s.find(r))
                .map(|e| {
                    let n = if e.name.is_empty() {
                        e.placeholder.clone().unwrap_or_default()
                    } else {
                        e.name.clone()
                    };
                    format!("\"{}\"", truncate(&n, 60))
                })
                .unwrap_or_else(|| r.to_string())
        };
        match self {
            Action::Click { r#ref } => format!("Click {}", label(r#ref)),
            Action::Type { r#ref, text, .. } => {
                format!("Type \"{}\" in {}", truncate(text, 40), label(r#ref))
            }
            Action::Select { r#ref, value } => format!("Select \"{value}\" in {}", label(r#ref)),
            Action::Scroll { direction, .. } => format!("Scroll {direction:?}").to_lowercase(),
            Action::Navigate { url } => format!("Open {url}"),
            Action::VisionClick { x, y } => format!("Click at ({x:.0}, {y:.0})"),
            Action::Key { key } => format!("Press {key}"),
            Action::Back => "Go back".into(),
            Action::Wait { ms } => format!("Wait {ms} ms"),
        }
    }
}

pub fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ScrollDirection {
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "UPPERCASE")]
pub enum ApprovalCategory {
    Payment,
    Submit,
    Send,
    Delete,
}

impl ApprovalCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            ApprovalCategory::Payment => "PAYMENT",
            ApprovalCategory::Submit => "SUBMIT",
            ApprovalCategory::Send => "SEND",
            ApprovalCategory::Delete => "DELETE",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "UPPERCASE")]
pub enum ApprovalDecision {
    Once,
    Task,
    Site,
    Always,
    Deny,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalRequest {
    pub step_id: String,
    pub category: ApprovalCategory,
    pub host: String,
    pub preview: String,
    pub action: Action,
}

/// Final state of a session.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SessionStatus {
    Running,
    WaitingApproval,
    WaitingUser,
    Done,
    Failed,
    Stopped,
    TakenOver,
}

impl SessionStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            SessionStatus::Running => "RUNNING",
            SessionStatus::WaitingApproval => "WAITING_APPROVAL",
            SessionStatus::WaitingUser => "WAITING_USER",
            SessionStatus::Done => "DONE",
            SessionStatus::Failed => "FAILED",
            SessionStatus::Stopped => "STOPPED",
            SessionStatus::TakenOver => "TAKEN_OVER",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StepResult {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default)]
    pub latency_ms: u64,
}

// ---------------------------------------------------------------------------
// WebSocket messages (extension <-> daemon)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ClientMsg {
    #[serde(rename = "session.create", rename_all = "camelCase")]
    SessionCreate {
        goal: String,
        #[serde(default = "ext")]
        client: ClientKind,
        #[serde(default)]
        url: Option<String>,
        #[serde(default)]
        max_steps: Option<u32>,
        /// Client-chosen id so it can correlate the reply.
        #[serde(default)]
        client_ref: Option<String>,
    },
    #[serde(rename = "session.attach", rename_all = "camelCase")]
    SessionAttach { session_id: String },
    #[serde(rename = "observe.dom", rename_all = "camelCase")]
    ObserveDom {
        session_id: String,
        request_id: String,
        snapshot: DomSnapshot,
    },
    #[serde(rename = "observe.vision", rename_all = "camelCase")]
    ObserveVision {
        session_id: String,
        request_id: String,
        screenshot: Screenshot,
    },
    #[serde(rename = "step.result", rename_all = "camelCase")]
    StepResult {
        session_id: String,
        step_id: String,
        #[serde(flatten)]
        result: StepResult,
    },
    #[serde(rename = "approval.reply", rename_all = "camelCase")]
    ApprovalReply {
        session_id: String,
        step_id: String,
        decision: ApprovalDecision,
    },
    #[serde(rename = "user.reply", rename_all = "camelCase")]
    UserReply {
        session_id: String,
        request_id: String,
        text: String,
    },
    #[serde(rename = "observe.error", rename_all = "camelCase")]
    ObserveError {
        session_id: String,
        request_id: String,
        message: String,
    },
    #[serde(rename = "takeover", rename_all = "camelCase")]
    Takeover { session_id: String },
    #[serde(rename = "stop", rename_all = "camelCase")]
    Stop { session_id: String },
    #[serde(rename = "ping")]
    Ping,
}

fn ext() -> ClientKind {
    ClientKind::Extension
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ObserveMode {
    Dom,
    Vision,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ServerMsg {
    #[serde(rename = "hello", rename_all = "camelCase")]
    Hello { version: String },
    #[serde(rename = "session.created", rename_all = "camelCase")]
    SessionCreated {
        session_id: String,
        goal: String,
        max_steps: u32,
        client_ref: Option<String>,
    },
    #[serde(rename = "observe.request", rename_all = "camelCase")]
    ObserveRequest {
        session_id: String,
        request_id: String,
        mode: ObserveMode,
    },
    #[serde(rename = "action", rename_all = "camelCase")]
    Action {
        session_id: String,
        step_id: String,
        seq: u32,
        action: Action,
        description: String,
    },
    #[serde(rename = "approval.request", rename_all = "camelCase")]
    ApprovalRequest {
        session_id: String,
        #[serde(flatten)]
        request: ApprovalRequest,
    },
    #[serde(rename = "user.question", rename_all = "camelCase")]
    UserQuestion {
        session_id: String,
        request_id: String,
        question: String,
    },
    #[serde(rename = "session.status", rename_all = "camelCase")]
    SessionStatus {
        session_id: String,
        status: SessionStatus,
        message: String,
        step: u32,
        max_steps: u32,
    },
    #[serde(rename = "step.log", rename_all = "camelCase")]
    StepLog {
        session_id: String,
        seq: u32,
        text: String,
        state: String,
    },
    #[serde(rename = "session.done", rename_all = "camelCase")]
    SessionDone {
        session_id: String,
        status: SessionStatus,
        summary: String,
        steps_used: u32,
        duration_ms: u64,
    },
    #[serde(rename = "error", rename_all = "camelCase")]
    Error {
        #[serde(skip_serializing_if = "Option::is_none")]
        session_id: Option<String>,
        message: String,
    },
    #[serde(rename = "pong")]
    Pong,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_parsing() {
        assert_eq!(host_of("https://User@Example.com:8080/a?b"), "example.com");
        assert_eq!(host_of("http://localhost/x"), "localhost");
        assert_eq!(host_of("about:blank"), "");
    }

    #[test]
    fn action_roundtrip() {
        let a = Action::Type {
            r#ref: "e3".into(),
            text: "hi".into(),
            submit: false,
        };
        let j = serde_json::to_string(&a).unwrap();
        assert!(j.contains("\"kind\":\"TYPE\""));
        let b: Action = serde_json::from_str(&j).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn client_msg_parse() {
        let m: ClientMsg = serde_json::from_str(
            r#"{"type":"step.result","sessionId":"s","stepId":"t","ok":true,"latencyMs":5}"#,
        )
        .unwrap();
        match m {
            ClientMsg::StepResult { result, .. } => assert!(result.ok),
            _ => panic!(),
        }
        let m: ClientMsg = serde_json::from_str(r#"{"type":"session.create","goal":"x"}"#).unwrap();
        assert!(matches!(m, ClientMsg::SessionCreate { .. }));
    }
}
