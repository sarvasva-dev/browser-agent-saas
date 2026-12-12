//! Safety policy: approval gate classification, approval grants, sensitive
//! domain blocklist and the loop guard (Part 3 §7, PRD §7.4).

use crate::protocol::{Action, ApprovalCategory, ApprovalDecision, DomElement, DomSnapshot};
use regex::Regex;
use std::collections::HashSet;
use std::sync::OnceLock;

struct Rules {
    payment: Regex,
    delete: Regex,
    send: Regex,
    submit: Regex,
}

fn rules() -> &'static Rules {
    static R: OnceLock<Rules> = OnceLock::new();
    R.get_or_init(|| Rules {
        payment: Regex::new(
            r"(?i)\b(pay|payment|buy|purchase|checkout|check out|place (your )?order|order now|confirm (and )?pay|subscribe|upgrade|donate|add money|transfer|book now)\b|₹|\$\s?\d",
        )
        .unwrap(),
        delete: Regex::new(
            r"(?i)\b(delete|remove|erase|discard|deactivate|close account|cancel (my )?(order|subscription|account|booking)|unsubscribe|empty trash)\b",
        )
        .unwrap(),
        send: Regex::new(r"(?i)\b(send|post|publish|tweet|reply|share|comment|message|invite|email)\b")
            .unwrap(),
        submit: Regex::new(
            r"(?i)\b(submit|register|sign ?up|create account|apply|confirm|finish|complete|save changes|update profile|book|reserve|accept|agree)\b",
        )
        .unwrap(),
    })
}

fn label(e: &DomElement) -> String {
    let mut s = e.name.clone();
    if let Some(v) = &e.value {
        if e.tag == "input" {
            s.push(' ');
            s.push_str(v);
        }
    }
    s
}

/// Decide whether an action needs user approval. `llm_flag` is the category
/// the model itself declared (it is trusted only to *add* a gate, never to
/// remove one).
pub fn classify(
    action: &Action,
    snap: Option<&DomSnapshot>,
    llm_flag: Option<ApprovalCategory>,
) -> Option<ApprovalCategory> {
    let r = rules();
    let from_text = |text: &str, is_submit_input: bool| -> Option<ApprovalCategory> {
        if r.payment.is_match(text) {
            Some(ApprovalCategory::Payment)
        } else if r.delete.is_match(text) {
            Some(ApprovalCategory::Delete)
        } else if r.send.is_match(text) {
            Some(ApprovalCategory::Send)
        } else if r.submit.is_match(text) || is_submit_input {
            Some(ApprovalCategory::Submit)
        } else {
            None
        }
    };
    let heuristic = match action {
        Action::Click { r#ref } => snap.and_then(|s| s.find(r#ref)).and_then(|e| {
            let is_submit = e.input_type.as_deref() == Some("submit");
            let clickable = matches!(e.role.as_str(), "button" | "link" | "menuitem" | "")
                || e.tag == "button"
                || is_submit;
            if clickable {
                from_text(&label(e), is_submit)
            } else {
                None
            }
        }),
        Action::Type { submit: true, .. } => Some(ApprovalCategory::Submit),
        Action::Key { key } if key.eq_ignore_ascii_case("enter") => {
            // Enter inside a form submits it.
            llm_flag.or(Some(ApprovalCategory::Submit))
        }
        _ => None,
    };
    // Strongest category wins: PAYMENT > DELETE > SEND > SUBMIT.
    match (heuristic, llm_flag) {
        (Some(a), Some(b)) => Some(stronger(a, b)),
        (a, b) => a.or(b),
    }
}

fn rank(c: ApprovalCategory) -> u8 {
    match c {
        ApprovalCategory::Payment => 4,
        ApprovalCategory::Delete => 3,
        ApprovalCategory::Send => 2,
        ApprovalCategory::Submit => 1,
    }
}

fn stronger(a: ApprovalCategory, b: ApprovalCategory) -> ApprovalCategory {
    if rank(a) >= rank(b) {
        a
    } else {
        b
    }
}

/// A persisted grant (SITE or ALWAYS scope).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Grant {
    pub category: ApprovalCategory,
    /// `None` = ALWAYS (any site).
    pub host: Option<String>,
}

/// Approval grants for one session: task-scoped plus persisted site/always.
#[derive(Debug, Default, Clone)]
pub struct Grants {
    task: HashSet<ApprovalCategory>,
    persisted: HashSet<Grant>,
}

impl Grants {
    pub fn with_persisted(persisted: impl IntoIterator<Item = Grant>) -> Self {
        Self {
            task: HashSet::new(),
            persisted: persisted.into_iter().collect(),
        }
    }

    /// PAYMENT is never auto-granted beyond the current task: money always
    /// needs a fresh decision per task.
    pub fn allows(&self, category: ApprovalCategory, host: &str) -> bool {
        if self.task.contains(&category) {
            return true;
        }
        if category == ApprovalCategory::Payment {
            return false;
        }
        self.persisted.contains(&Grant {
            category,
            host: None,
        }) || self.persisted.contains(&Grant {
            category,
            host: Some(host.to_string()),
        })
    }

    /// Record a decision; returns the grant that should be persisted, if any.
    pub fn record(
        &mut self,
        decision: ApprovalDecision,
        category: ApprovalCategory,
        host: &str,
    ) -> Option<Grant> {
        match decision {
            ApprovalDecision::Once | ApprovalDecision::Deny => None,
            ApprovalDecision::Task => {
                self.task.insert(category);
                None
            }
            ApprovalDecision::Site | ApprovalDecision::Always => {
                self.task.insert(category);
                if category == ApprovalCategory::Payment {
                    return None;
                }
                let g = Grant {
                    category,
                    host: (decision == ApprovalDecision::Site).then(|| host.to_string()),
                };
                self.persisted.insert(g.clone());
                Some(g)
            }
        }
    }
}

/// Default sensitive-domain blocklist (banking / medical / government ID).
/// The owner can edit it from the dashboard / app settings.
pub const DEFAULT_BLOCKLIST: &[&str] = &[
    "onlinesbi.sbi",
    "netbanking.hdfcbank.com",
    "infinity.icicibank.com",
    "axisbank.com",
    "kotak.com",
    "uidai.gov.in",
    "incometax.gov.in",
    "*.bank",
    "*netbanking*",
];

/// Pattern match: `*.bank` suffix, `*foo*` contains, `foo.com` exact or subdomain.
pub fn host_blocked(host: &str, patterns: &[String]) -> Option<String> {
    let h = host.to_ascii_lowercase();
    for p in patterns {
        let p = p.trim().to_ascii_lowercase();
        if p.is_empty() {
            continue;
        }
        let hit = if p.starts_with('*') && p.ends_with('*') && p.len() > 2 {
            h.contains(&p[1..p.len() - 1])
        } else if let Some(suffix) = p.strip_prefix("*.") {
            h == suffix || h.ends_with(&format!(".{suffix}"))
        } else {
            h == p || h.ends_with(&format!(".{p}"))
        };
        if hit {
            return Some(p);
        }
    }
    None
}

/// Same action repeated `limit` times in a row on the same URL -> stuck.
#[derive(Debug, Default)]
pub struct LoopGuard {
    last: Option<String>,
    count: u32,
}

impl LoopGuard {
    pub fn observe(&mut self, url: &str, action: &Action) -> u32 {
        let sig = format!("{url}|{}", action.signature());
        if self.last.as_deref() == Some(&sig) {
            self.count += 1;
        } else {
            self.last = Some(sig);
            self.count = 1;
        }
        self.count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap_with(name: &str, role: &str) -> DomSnapshot {
        DomSnapshot {
            url: "https://shop.example/cart".into(),
            elements: vec![DomElement {
                r#ref: "e1".into(),
                name: name.into(),
                role: role.into(),
                tag: "button".into(),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    fn click() -> Action {
        Action::Click { r#ref: "e1".into() }
    }

    #[test]
    fn classifies_buttons() {
        let c = |n| classify(&click(), Some(&snap_with(n, "button")), None);
        assert_eq!(c("Place your order"), Some(ApprovalCategory::Payment));
        assert_eq!(c("Pay ₹499"), Some(ApprovalCategory::Payment));
        assert_eq!(c("Delete repository"), Some(ApprovalCategory::Delete));
        assert_eq!(c("Send"), Some(ApprovalCategory::Send));
        assert_eq!(c("Register"), Some(ApprovalCategory::Submit));
        assert_eq!(c("Next page"), None);
        assert_eq!(c("Search"), None);
    }

    #[test]
    fn llm_flag_only_adds() {
        let s = snap_with("Pay now", "button");
        assert_eq!(
            classify(&click(), Some(&s), Some(ApprovalCategory::Submit)),
            Some(ApprovalCategory::Payment)
        );
        let s = snap_with("Continue", "button");
        assert_eq!(
            classify(&click(), Some(&s), Some(ApprovalCategory::Send)),
            Some(ApprovalCategory::Send)
        );
    }

    #[test]
    fn grants_scopes() {
        let mut g = Grants::default();
        assert!(!g.allows(ApprovalCategory::Submit, "a.com"));
        assert!(g
            .record(ApprovalDecision::Once, ApprovalCategory::Submit, "a.com")
            .is_none());
        assert!(!g.allows(ApprovalCategory::Submit, "a.com"));
        let p = g.record(ApprovalDecision::Site, ApprovalCategory::Submit, "a.com");
        assert_eq!(p.unwrap().host.as_deref(), Some("a.com"));
        let fresh = Grants::with_persisted(vec![Grant {
            category: ApprovalCategory::Submit,
            host: Some("a.com".into()),
        }]);
        assert!(fresh.allows(ApprovalCategory::Submit, "a.com"));
        assert!(!fresh.allows(ApprovalCategory::Submit, "b.com"));
    }

    #[test]
    fn payment_never_persisted() {
        let mut g = Grants::default();
        assert!(g
            .record(ApprovalDecision::Always, ApprovalCategory::Payment, "a.com")
            .is_none());
        assert!(g.allows(ApprovalCategory::Payment, "a.com")); // this task only
        let fresh = Grants::with_persisted(vec![Grant {
            category: ApprovalCategory::Payment,
            host: None,
        }]);
        assert!(!fresh.allows(ApprovalCategory::Payment, "a.com"));
    }

    #[test]
    fn blocklist_patterns() {
        let pats: Vec<String> = DEFAULT_BLOCKLIST.iter().map(|s| s.to_string()).collect();
        assert!(host_blocked("onlinesbi.sbi", &pats).is_some());
        assert!(host_blocked("retail.onlinesbi.sbi", &pats).is_some());
        assert!(host_blocked("my.netbanking.example.com", &pats).is_some());
        assert!(host_blocked("foo.bank", &pats).is_some());
        assert!(host_blocked("example.com", &pats).is_none());
        assert!(host_blocked("notaxisbank.com", &pats).is_none());
    }

    #[test]
    fn loop_guard_counts() {
        let mut g = LoopGuard::default();
        assert_eq!(g.observe("u", &click()), 1);
        assert_eq!(g.observe("u", &click()), 2);
        assert_eq!(g.observe("u", &click()), 3);
        assert_eq!(g.observe("v", &click()), 1);
    }
}
