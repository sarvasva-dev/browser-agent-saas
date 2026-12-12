//! Server-side redaction (defense in depth). Clients already redact password /
//! OTP / card inputs; this pass makes sure nothing that *looks* like a secret
//! reaches an LLM prompt even if a client forgot (Part 3 §7 rule 1).

use crate::protocol::DomSnapshot;
use regex::Regex;
use std::sync::OnceLock;

fn card_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\b\d(?:[ -]?\d){12,18}\b").unwrap())
}

fn secret_name_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?i)pass(word|code)?|pin\b|otp|one[- ]?time|cvv|cvc|security code|card number|ssn|aadhaar|secret|api[ _-]?key|token").unwrap()
    })
}

fn otp_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^\s*\d{4,8}\s*$").unwrap())
}

fn luhn_ok(digits: &str) -> bool {
    let ds: Vec<u32> = digits.chars().filter_map(|c| c.to_digit(10)).collect();
    if ds.len() < 13 {
        return false;
    }
    let mut sum = 0;
    for (i, d) in ds.iter().rev().enumerate() {
        let mut v = *d;
        if i % 2 == 1 {
            v *= 2;
            if v > 9 {
                v -= 9;
            }
        }
        sum += v;
    }
    sum % 10 == 0
}

/// Replace card-like numbers (Luhn valid) inside free text.
pub fn scrub_text(s: &str) -> String {
    card_re()
        .replace_all(s, |c: &regex::Captures| {
            if luhn_ok(&c[0]) {
                "[REDACTED:card]".to_string()
            } else {
                c[0].to_string()
            }
        })
        .into_owned()
}

/// Redact secret-looking values in a snapshot in place. Returns how many
/// values were redacted.
pub fn redact_snapshot(snap: &mut DomSnapshot) -> usize {
    let mut n = 0;
    for e in &mut snap.elements {
        let Some(v) = e.value.as_ref() else { continue };
        if v.is_empty() || v.starts_with("[REDACTED") {
            continue;
        }
        let t = e.input_type.as_deref().unwrap_or("").to_ascii_lowercase();
        let label = format!("{} {}", e.name, e.placeholder.as_deref().unwrap_or(""));
        let kind = if t == "password" {
            Some("password")
        } else if secret_name_re().is_match(&label) {
            if otp_re().is_match(v) {
                Some("otp")
            } else {
                Some("secret")
            }
        } else if luhn_ok(v) && card_re().is_match(v) {
            Some("card")
        } else {
            None
        };
        if let Some(k) = kind {
            e.value = Some(format!("[REDACTED:{k}]"));
            n += 1;
        } else {
            let s = scrub_text(v);
            if &s != v {
                e.value = Some(s);
                n += 1;
            }
        }
    }
    snap.text = scrub_text(&snap.text);
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::DomElement;

    fn el(name: &str, t: &str, v: &str) -> DomElement {
        DomElement {
            r#ref: "e".into(),
            name: name.into(),
            input_type: Some(t.into()),
            value: Some(v.into()),
            ..Default::default()
        }
    }

    #[test]
    fn redacts_password_otp_card() {
        let mut s = DomSnapshot {
            url: "https://x".into(),
            elements: vec![
                el("Password", "password", "hunter2"),
                el("Enter OTP", "text", "123456"),
                el("Number", "text", "4111 1111 1111 1111"),
                el("Name", "text", "Sarvasva"),
            ],
            text: "card 4111111111111111 on file".into(),
            ..Default::default()
        };
        assert_eq!(redact_snapshot(&mut s), 3);
        assert_eq!(s.elements[0].value.as_deref(), Some("[REDACTED:password]"));
        assert_eq!(s.elements[1].value.as_deref(), Some("[REDACTED:otp]"));
        assert_eq!(s.elements[2].value.as_deref(), Some("[REDACTED:card]"));
        assert_eq!(s.elements[3].value.as_deref(), Some("Sarvasva"));
        assert!(s.text.contains("[REDACTED:card]"));
    }

    #[test]
    fn keeps_non_luhn_numbers() {
        assert_eq!(scrub_text("order 1234567890123"), "order 1234567890123");
        assert_eq!(scrub_text("x 4111111111111111 y"), "x [REDACTED:card] y");
    }
}
