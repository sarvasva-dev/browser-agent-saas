//! TOON (Token-Oriented Object Notation) encoder for DOM snapshots (Part 3 §10).
//!
//! Uniform element rows are written once as a header plus one CSV-like line per
//! element, which is ~30-50% fewer tokens than the equivalent JSON.
//!
//! ```text
//! page{url,title,scroll}: https://x.com/login,Login,0/1200
//! elements[2]{ref,role,name,value,state}:
//!   e1,textbox,Email,,
//!   e2,button,Sign in,,
//! ```

use crate::protocol::{truncate, DomSnapshot};

/// Quote a TOON cell when it contains a delimiter, quote, newline or edge spaces.
pub fn cell(s: &str) -> String {
    let s = s.replace(['\n', '\r', '\t'], " ");
    let needs = s.contains(',')
        || s.contains('"')
        || s.contains(':')
        || s.starts_with(' ')
        || s.ends_with(' ');
    if needs {
        format!("\"{}\"", s.replace('"', "\\\""))
    } else {
        s
    }
}

fn state_of(e: &crate::protocol::DomElement) -> String {
    let mut st: Vec<String> = Vec::new();
    if e.disabled {
        st.push("disabled".into());
    }
    if e.checked {
        st.push("checked".into());
    }
    if !e.in_view {
        st.push("offscreen".into());
    }
    if let Some(t) = &e.input_type {
        if !t.is_empty() && t != "text" {
            st.push(format!("type={t}"));
        }
    }
    if let Some(p) = &e.placeholder {
        if !p.is_empty() && e.name.is_empty() {
            st.push(format!("ph={}", truncate(p, 40)));
        }
    }
    if let Some(h) = &e.href {
        if !h.is_empty() && !h.starts_with("javascript:") {
            st.push(format!("href={}", truncate(h, 80)));
        }
    }
    if let Some(opts) = &e.options {
        if !opts.is_empty() {
            let o: Vec<String> = opts.iter().take(12).map(|x| truncate(x, 30)).collect();
            st.push(format!("options={}", o.join("|")));
        }
    }
    st.join(" ")
}

/// Encode a DOM snapshot as TOON, capping element count and text length so a
/// single page never blows the token budget.
pub fn encode_snapshot(snap: &DomSnapshot, max_elements: usize, max_text: usize) -> String {
    let mut out = String::new();
    let scroll = format!(
        "{:.0}/{:.0}",
        snap.viewport.scroll_y, snap.viewport.scroll_height
    );
    out.push_str("page{url,title,scroll}: ");
    out.push_str(&cell(&truncate(&snap.url, 200)));
    out.push(',');
    out.push_str(&cell(&truncate(&snap.title, 120)));
    out.push(',');
    out.push_str(&scroll);
    out.push('\n');

    // Prefer in-view elements first, keep original order inside each group.
    let mut els: Vec<_> = snap.elements.iter().filter(|e| e.in_view).collect();
    els.extend(snap.elements.iter().filter(|e| !e.in_view));
    let shown = els.len().min(max_elements);
    out.push_str(&format!(
        "elements[{shown}]{{ref,role,name,value,state}}:\n"
    ));
    for e in els.into_iter().take(max_elements) {
        let name = if e.name.is_empty() {
            e.placeholder.clone().unwrap_or_default()
        } else {
            e.name.clone()
        };
        out.push_str("  ");
        out.push_str(&cell(&e.r#ref));
        out.push(',');
        out.push_str(&cell(if e.role.is_empty() { &e.tag } else { &e.role }));
        out.push(',');
        out.push_str(&cell(&truncate(&name, 80)));
        out.push(',');
        out.push_str(&cell(&truncate(e.value.as_deref().unwrap_or(""), 60)));
        out.push(',');
        out.push_str(&cell(&state_of(e)));
        out.push('\n');
    }
    if snap.elements.len() > shown {
        out.push_str(&format!(
            "  # {} more elements omitted (scroll to see)\n",
            snap.elements.len() - shown
        ));
    }
    let text = snap.text.trim();
    if !text.is_empty() {
        out.push_str("text: ");
        out.push_str(&truncate(&text.replace('\n', " "), max_text));
        out.push('\n');
    }
    out
}

/// Rough token estimate (~4 chars per token) used by the router tiering.
pub fn estimate_tokens(s: &str) -> usize {
    s.len().div_ceil(4)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{DomElement, DomSnapshot};

    fn snap() -> DomSnapshot {
        DomSnapshot {
            url: "https://example.com/login".into(),
            title: "Login, please".into(),
            elements: vec![
                DomElement {
                    r#ref: "e1".into(),
                    role: "textbox".into(),
                    name: "Email".into(),
                    in_view: true,
                    ..Default::default()
                },
                DomElement {
                    r#ref: "e2".into(),
                    role: "button".into(),
                    name: "Sign in".into(),
                    disabled: true,
                    in_view: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn encodes_rows() {
        let t = encode_snapshot(&snap(), 100, 500);
        assert!(t.contains("elements[2]{ref,role,name,value,state}:"));
        assert!(t.contains("  e1,textbox,Email,,\n"));
        assert!(t.contains("  e2,button,Sign in,,disabled\n"));
        assert!(t.contains("\"Login, please\""));
    }

    #[test]
    fn toon_smaller_than_json() {
        let mut s = snap();
        for i in 3..60 {
            s.elements.push(DomElement {
                r#ref: format!("e{i}"),
                role: "link".into(),
                name: format!("Product number {i}"),
                in_view: true,
                ..Default::default()
            });
        }
        let toon = encode_snapshot(&s, 200, 0);
        let json = serde_json::to_string(&s.elements).unwrap();
        assert!(
            toon.len() * 2 < json.len(),
            "{} vs {}",
            toon.len(),
            json.len()
        );
    }

    #[test]
    fn caps_elements() {
        let mut s = snap();
        for i in 3..10 {
            s.elements.push(DomElement {
                r#ref: format!("e{i}"),
                ..Default::default()
            });
        }
        let t = encode_snapshot(&s, 3, 0);
        assert!(t.contains("elements[3]"));
        assert!(t.contains("6 more elements omitted"));
    }
}
