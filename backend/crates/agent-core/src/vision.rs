//! C1 local vision: Akshar OCR (Part 3 §11). Screenshot -> word boxes -> label
//! match -> bbox centre. No LLM call, screenshot never leaves the machine.

use async_trait::async_trait;
use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct WordBox {
    pub text: String,
    /// [x0, y0, x1, y1] in image pixels.
    pub bbox: [f64; 4],
    #[serde(default = "one")]
    pub confidence: f64,
}

fn one() -> f64 {
    1.0
}

#[async_trait]
pub trait LocalOcr: Send + Sync {
    async fn ocr(&self, mime: &str, bytes: Vec<u8>) -> Result<Vec<WordBox>, String>;
}

/// HTTP client for an Akshar server (`AKSHAR_URL`, e.g. http://127.0.0.1:8000).
/// Sends the image as the raw request body to `{url}/ocr?mode=tiled&json=1`
/// and accepts either `{lines:[{text,bbox,confidence}]}` or
/// `{words:[...]}` / a bare array.
pub struct AksharClient {
    url: String,
    http: reqwest::Client,
}

impl AksharClient {
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(8))
                .build()
                .expect("http"),
        }
    }
}

fn parse_boxes(v: &Value) -> Vec<WordBox> {
    let arr = v
        .get("lines")
        .or_else(|| v.get("words"))
        .or_else(|| v.get("boxes"))
        .unwrap_or(v);
    arr.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| serde_json::from_value::<WordBox>(x.clone()).ok())
                .collect()
        })
        .unwrap_or_default()
}

#[async_trait]
impl LocalOcr for AksharClient {
    async fn ocr(&self, mime: &str, bytes: Vec<u8>) -> Result<Vec<WordBox>, String> {
        let url = format!("{}/ocr?mode=tiled&json=1", self.url.trim_end_matches('/'));
        let r = self
            .http
            .post(url)
            .header("content-type", mime)
            .body(bytes)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !r.status().is_success() {
            return Err(format!("akshar {}", r.status()));
        }
        let v: Value = r.json().await.map_err(|e| e.to_string())?;
        Ok(parse_boxes(&v))
    }
}

fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect::<String>()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Outcome of matching a label against OCR boxes.
#[derive(Debug, Clone, PartialEq)]
pub enum LabelMatch {
    /// Unique match: centre point in image pixels.
    Hit {
        x: f64,
        y: f64,
        text: String,
    },
    /// Same label at several places -> do not guess (doc §11 rule).
    Ambiguous(usize),
    None,
}

/// Find `label` among OCR boxes (exact normalised match first, then
/// containment). Boxes under `min_conf` are ignored.
pub fn match_label(boxes: &[WordBox], label: &str, min_conf: f64) -> LabelMatch {
    let want = norm(label);
    if want.is_empty() {
        return LabelMatch::None;
    }
    let good: Vec<&WordBox> = boxes.iter().filter(|b| b.confidence >= min_conf).collect();
    let exact: Vec<&&WordBox> = good.iter().filter(|b| norm(&b.text) == want).collect();
    let pool: Vec<&&WordBox> = if exact.is_empty() {
        good.iter()
            .filter(|b| {
                let t = norm(&b.text);
                !t.is_empty() && (t.contains(&want) || (want.contains(&t) && t.len() >= 3))
            })
            .collect()
    } else {
        exact
    };
    match pool.len() {
        0 => LabelMatch::None,
        1 => {
            let b = pool[0];
            LabelMatch::Hit {
                x: (b.bbox[0] + b.bbox[2]) / 2.0,
                y: (b.bbox[1] + b.bbox[3]) / 2.0,
                text: b.text.clone(),
            }
        }
        n => LabelMatch::Ambiguous(n),
    }
}

/// Pull a quoted label out of a vision target description, e.g.
/// `the "Submit" button` -> `Submit`. Falls back to the whole target.
pub fn label_from_target(target: &str) -> String {
    for q in ['"', '\'', '“'] {
        if let Some(start) = target.find(q) {
            let close = if q == '“' { '”' } else { q };
            let rest = &target[start + q.len_utf8()..];
            if let Some(end) = rest.find(close) {
                let l = rest[..end].trim();
                if !l.is_empty() {
                    return l.to_string();
                }
            }
        }
    }
    target.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wb(t: &str, x: f64) -> WordBox {
        WordBox {
            text: t.into(),
            bbox: [x, 10.0, x + 40.0, 30.0],
            confidence: 0.9,
        }
    }

    #[test]
    fn unique_and_ambiguous() {
        let boxes = vec![wb("Email", 0.0), wb("Submit", 100.0), wb("Cancel", 200.0)];
        assert_eq!(
            match_label(&boxes, "submit", 0.6),
            LabelMatch::Hit {
                x: 120.0,
                y: 20.0,
                text: "Submit".into()
            }
        );
        let boxes = vec![wb("Submit", 0.0), wb("Submit", 100.0)];
        assert_eq!(match_label(&boxes, "Submit", 0.6), LabelMatch::Ambiguous(2));
        assert_eq!(match_label(&boxes, "Login", 0.6), LabelMatch::None);
    }

    #[test]
    fn low_confidence_ignored() {
        let mut b = wb("Submit", 0.0);
        b.confidence = 0.2;
        assert_eq!(match_label(&[b], "Submit", 0.6), LabelMatch::None);
    }

    #[test]
    fn label_extraction() {
        assert_eq!(label_from_target("the \"Sign in\" button"), "Sign in");
        assert_eq!(label_from_target("blue play icon"), "blue play icon");
    }

    #[test]
    fn parse_akshar_shapes() {
        let v: Value =
            serde_json::from_str(r#"{"lines":[{"text":"Go","bbox":[1,2,3,4],"confidence":0.8}]}"#)
                .unwrap();
        assert_eq!(parse_boxes(&v).len(), 1);
        let v: Value = serde_json::from_str(r#"[{"text":"Go","bbox":[1,2,3,4]}]"#).unwrap();
        assert_eq!(parse_boxes(&v)[0].confidence, 1.0);
    }
}
