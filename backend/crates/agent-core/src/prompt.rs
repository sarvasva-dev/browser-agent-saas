//! Prompt builders (TOON in) and strict JSON decision parsing (JSON out).

use crate::protocol::{Action, ApprovalCategory, ScrollDirection};
use serde::Deserialize;
use serde_json::Value;

pub const SYSTEM_PROMPT: &str = r#"You are a careful browser agent. You control a real web browser for the user, one action per turn, until the user's goal is complete.

Each turn you get: the GOAL, the HISTORY of previous steps (with results), and the current PAGE in TOON format:
  page{url,title,scroll}: <url>,<title>,<scrollY>/<scrollHeight>
  elements[N]{ref,role,name,value,state}:
    <ref>,<role>,<name>,<current value>,<state flags>
  text: <visible page text excerpt>

Reply with ONE JSON object only (no prose, no markdown):
{
  "thought": "short reasoning about the page and what to do next",
  "status": "very short user-facing status, e.g. 'Filling email'",
  "action": "click | type | select | scroll | navigate | key | back | wait | vision | ask_user | done | fail",
  "ref": "element ref for click/type/select (must exist in elements)",
  "text": "text to type (type action)",
  "submit": false,
  "value": "option to choose (select action)",
  "url": "absolute URL (navigate action)",
  "direction": "down | up (scroll action)",
  "key": "Enter | Escape | Tab | ArrowDown ... (key action)",
  "target": "visual description of the thing to click (vision action)",
  "question": "question for the user (ask_user action)",
  "summary": "what was achieved / found (done) or why it cannot be done (fail)",
  "sensitive": null
}

Rules:
- Use ONLY refs listed in the current elements. Never invent refs.
- "type" replaces the field's content. Set "submit": true only if pressing Enter should submit right after typing.
- If the element you need is not in the list, try "scroll" first; if the page is a canvas/graphic or the element is clearly visible but missing from the DOM, use "vision" with a precise "target" description.
- Set "sensitive" to "PAYMENT", "SUBMIT", "SEND" or "DELETE" when the action pays money, submits a form, sends/posts a message, or deletes something. The user will be asked to approve.
- NEVER type passwords, OTPs, card numbers or CVV, and never guess personal data. Values shown as [REDACTED:...] are hidden from you on purpose. If login or such data is needed, use "ask_user" (for non-secret info) or "fail" with summary "Login/secret needed - please take over".
- If the user denied an approval, do not retry the same action; find another way or "fail".
- Answer questions by reading the page text; when the goal is information, put the answer in "summary" of "done".
- Prefer "navigate" to a known URL or a search engine (https://www.google.com/search?q=...) when the current page is unrelated to the goal.
- When the goal is achieved, reply "done" with a helpful summary in the user's language (Hinglish if the goal is Hinglish).
"#;

pub const VISION_PROMPT: &str = r#"You are the vision module of a browser agent. You see a screenshot of the current viewport.
Find the UI element described by TARGET and reply with ONE JSON object only:
{"found": true, "x": <center x in image pixels>, "y": <center y in image pixels>, "label": "visible text of the element", "sensitive": null}
If it is not visible, reply {"found": false, "reason": "..."}.
Set "sensitive" to PAYMENT/SUBMIT/SEND/DELETE if clicking it pays, submits, sends or deletes."#;

/// What the model decided for this turn.
#[derive(Debug, Clone, PartialEq)]
pub enum DecisionKind {
    Act(Action),
    Vision { target: String },
    AskUser { question: String },
    Done { summary: String },
    Fail { reason: String },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    pub thought: String,
    pub status: String,
    pub kind: DecisionKind,
    pub sensitive: Option<ApprovalCategory>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawDecision {
    thought: String,
    status: String,
    action: String,
    #[serde(alias = "element", alias = "id")]
    r#ref: Value,
    text: String,
    submit: bool,
    value: String,
    url: String,
    direction: String,
    key: String,
    target: String,
    question: String,
    summary: String,
    reason: String,
    sensitive: Value,
}

/// Pull the first balanced JSON object out of a model reply (handles ```json
/// fences and chatter around it).
pub fn extract_json(s: &str) -> Option<&str> {
    let bytes = s.as_bytes();
    let start = s.find('{')?;
    let mut depth = 0i32;
    let mut in_str = false;
    let mut esc = false;
    for (i, &b) in bytes.iter().enumerate().skip(start) {
        if in_str {
            match b {
                _ if esc => esc = false,
                b'\\' => esc = true,
                b'"' => in_str = false,
                _ => {}
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&s[start..=i]);
                }
            }
            _ => {}
        }
    }
    None
}

fn parse_category(v: &Value) -> Option<ApprovalCategory> {
    match v.as_str()?.to_ascii_uppercase().as_str() {
        "PAYMENT" => Some(ApprovalCategory::Payment),
        "SUBMIT" => Some(ApprovalCategory::Submit),
        "SEND" => Some(ApprovalCategory::Send),
        "DELETE" => Some(ApprovalCategory::Delete),
        _ => None,
    }
}

fn ref_str(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Value::Number(n) => Some(format!("e{n}")),
        _ => None,
    }
}

pub fn parse_decision(content: &str) -> Result<Decision, String> {
    let js = extract_json(content).ok_or("no JSON object in model reply")?;
    let raw: RawDecision = serde_json::from_str(js).map_err(|e| format!("invalid JSON: {e}"))?;
    let need_ref = || ref_str(&raw.r#ref).ok_or_else(|| format!("'{}' needs a ref", raw.action));
    let action = raw.action.trim().to_ascii_lowercase();
    let kind = match action.as_str() {
        "click" => DecisionKind::Act(Action::Click { r#ref: need_ref()? }),
        "type" | "fill" | "input" => DecisionKind::Act(Action::Type {
            r#ref: need_ref()?,
            text: raw.text.clone(),
            submit: raw.submit,
        }),
        "select" => DecisionKind::Act(Action::Select {
            r#ref: need_ref()?,
            value: if raw.value.is_empty() {
                raw.text.clone()
            } else {
                raw.value.clone()
            },
        }),
        "scroll" => DecisionKind::Act(Action::Scroll {
            direction: if raw.direction.eq_ignore_ascii_case("up") {
                ScrollDirection::Up
            } else {
                ScrollDirection::Down
            },
            r#ref: ref_str(&raw.r#ref),
        }),
        "navigate" | "goto" | "open" => {
            let url = raw.url.trim().to_string();
            if url.is_empty() {
                return Err("navigate needs a url".into());
            }
            let has_scheme = url
                .split_once(':')
                .map(|(sch, _)| !sch.is_empty() && sch.chars().all(|c| c.is_ascii_alphabetic()))
                .unwrap_or(false);
            let url = if has_scheme {
                url
            } else {
                format!("https://{url}")
            };
            if !(url.starts_with("http://") || url.starts_with("https://")) {
                return Err(format!("refusing non-http url {url}"));
            }
            DecisionKind::Act(Action::Navigate { url })
        }
        "key" | "press" => DecisionKind::Act(Action::Key {
            key: if raw.key.is_empty() {
                "Enter".into()
            } else {
                raw.key.clone()
            },
        }),
        "back" => DecisionKind::Act(Action::Back),
        "wait" => DecisionKind::Act(Action::Wait { ms: 1500 }),
        "vision" | "vision_click" | "screenshot" => DecisionKind::Vision {
            target: if raw.target.is_empty() {
                raw.thought.clone()
            } else {
                raw.target.clone()
            },
        },
        "ask_user" | "ask" => DecisionKind::AskUser {
            question: if raw.question.is_empty() {
                raw.summary.clone()
            } else {
                raw.question.clone()
            },
        },
        "done" | "finish" | "complete" => DecisionKind::Done {
            summary: raw.summary.clone(),
        },
        "fail" | "error" | "abort" => DecisionKind::Fail {
            reason: if raw.summary.is_empty() {
                raw.reason.clone()
            } else {
                raw.summary.clone()
            },
        },
        other => return Err(format!("unknown action '{other}'")),
    };
    Ok(Decision {
        thought: raw.thought,
        status: raw.status,
        kind,
        sensitive: parse_category(&raw.sensitive),
    })
}

/// Result of the C2 vision locate call.
#[derive(Debug, Clone, PartialEq)]
pub struct VisionHit {
    pub x: f64,
    pub y: f64,
    pub label: String,
    pub sensitive: Option<ApprovalCategory>,
}

pub fn parse_vision(content: &str, img_w: u32, img_h: u32) -> Result<Option<VisionHit>, String> {
    let js = extract_json(content).ok_or("no JSON in vision reply")?;
    let v: Value = serde_json::from_str(js).map_err(|e| e.to_string())?;
    if v.get("found").and_then(Value::as_bool) == Some(false) {
        return Ok(None);
    }
    let num = |k: &str| v.get(k).and_then(Value::as_f64);
    let (Some(mut x), Some(mut y)) = (num("x"), num("y")) else {
        return Err("vision reply missing x/y".into());
    };
    // Some VLMs answer in 0..1 fractions or 0..1000 normalised space.
    if x <= 1.0 && y <= 1.0 {
        x *= img_w as f64;
        y *= img_h as f64;
    } else if (x > img_w as f64 || y > img_h as f64) && x <= 1000.0 && y <= 1000.0 {
        x = x / 1000.0 * img_w as f64;
        y = y / 1000.0 * img_h as f64;
    }
    if x < 0.0 || y < 0.0 || x > img_w as f64 || y > img_h as f64 {
        return Err(format!("vision point ({x},{y}) outside image"));
    }
    Ok(Some(VisionHit {
        x,
        y,
        label: v
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        sensitive: v.get("sensitive").and_then(parse_category),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fenced_click() {
        let d = parse_decision(
            "Sure!\n```json\n{\"thought\":\"t\",\"action\":\"click\",\"ref\":\"e4\",\"sensitive\":\"submit\"}\n```",
        )
        .unwrap();
        assert_eq!(
            d.kind,
            DecisionKind::Act(Action::Click { r#ref: "e4".into() })
        );
        assert_eq!(d.sensitive, Some(ApprovalCategory::Submit));
    }

    #[test]
    fn parses_numeric_ref_and_navigate() {
        let d = parse_decision(r#"{"action":"click","ref":7}"#).unwrap();
        assert_eq!(
            d.kind,
            DecisionKind::Act(Action::Click { r#ref: "e7".into() })
        );
        let d = parse_decision(r#"{"action":"navigate","url":"example.com"}"#).unwrap();
        assert_eq!(
            d.kind,
            DecisionKind::Act(Action::Navigate {
                url: "https://example.com".into()
            })
        );
        assert!(parse_decision(r#"{"action":"navigate","url":"javascript:alert(1)"}"#).is_err());
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse_decision("no json here").is_err());
        assert!(parse_decision(r#"{"action":"click"}"#).is_err());
        assert!(parse_decision(r#"{"action":"dance"}"#).is_err());
    }

    #[test]
    fn braces_inside_strings() {
        let d =
            parse_decision(r#"{"thought":"a } b","action":"done","summary":"ok {x}"}"#).unwrap();
        assert_eq!(
            d.kind,
            DecisionKind::Done {
                summary: "ok {x}".into()
            }
        );
    }

    #[test]
    fn vision_coordinates() {
        let h = parse_vision(r#"{"found":true,"x":100,"y":50,"label":"Go"}"#, 800, 600)
            .unwrap()
            .unwrap();
        assert_eq!((h.x, h.y), (100.0, 50.0));
        let h = parse_vision(r#"{"found":true,"x":0.5,"y":0.5}"#, 800, 600)
            .unwrap()
            .unwrap();
        assert_eq!((h.x, h.y), (400.0, 300.0));
        let h = parse_vision(r#"{"found":true,"x":900,"y":500}"#, 800, 600)
            .unwrap()
            .unwrap();
        assert_eq!((h.x, h.y), (720.0, 300.0));
        assert!(parse_vision(r#"{"found":false}"#, 10, 10)
            .unwrap()
            .is_none());
    }
}
