//! SQLite store: sessions, append-only step ledger, approval grants, settings.
//! Screenshots live on local disk under `LOCAL_STORAGE_DIR/{session}/{seq}.jpg`.

use agent_core::agent::{Ledger, SessionUpdate, StepRecord};
use agent_core::policy::{Grant, DEFAULT_BLOCKLIST};
use agent_core::protocol::{ApprovalCategory, Screenshot};
use async_trait::async_trait;
use base64::Engine;
use serde::Serialize;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};
use std::path::{Path, PathBuf};
use std::str::FromStr;

pub async fn connect(url: &str) -> anyhow::Result<SqlitePool> {
    if let Some(path) = url.strip_prefix("sqlite://") {
        if path != ":memory:" {
            if let Some(dir) = Path::new(path).parent() {
                std::fs::create_dir_all(dir)?;
            }
        }
    }
    let opts = SqliteConnectOptions::from_str(url)?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(if url.contains(":memory:") { 1 } else { 5 })
        .connect_with(opts)
        .await?;
    sqlx::migrate!("./migrations").run(&pool).await?;
    Ok(pool)
}

#[derive(Clone)]
pub struct Store {
    pub pool: SqlitePool,
    pub storage_dir: PathBuf,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionRow {
    pub id: String,
    pub client: String,
    pub goal: String,
    pub status: String,
    pub site_host: Option<String>,
    pub start_url: Option<String>,
    pub summary: Option<String>,
    pub steps_used: i64,
    pub max_steps: i64,
    pub tokens_used: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepRow {
    pub seq: i64,
    pub action: String,
    pub target_ref: Option<String>,
    pub description: String,
    pub thought: String,
    pub url: Option<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub key_label: Option<String>,
    pub tokens: Option<i64>,
    pub approval: String,
    pub ok: bool,
    pub result: Option<String>,
    pub screenshot: Option<String>,
    pub created_at: String,
}

fn session_row(r: &sqlx::sqlite::SqliteRow) -> SessionRow {
    SessionRow {
        id: r.get("id"),
        client: r.get("client"),
        goal: r.get("goal"),
        status: r.get("status"),
        site_host: r.get("site_host"),
        start_url: r.get("start_url"),
        summary: r.get("summary"),
        steps_used: r.get("steps_used"),
        max_steps: r.get("max_steps"),
        tokens_used: r.get("tokens_used"),
        created_at: r.get("created_at"),
        updated_at: r.get("updated_at"),
    }
}

fn cat_from(s: &str) -> Option<ApprovalCategory> {
    serde_json::from_value(serde_json::Value::String(s.to_string())).ok()
}

impl Store {
    pub async fn create_session(
        &self,
        id: &str,
        client: &str,
        goal: &str,
        start_url: Option<&str>,
        max_steps: u32,
    ) -> sqlx::Result<()> {
        sqlx::query(
            "INSERT INTO browser_sessions (id, client, goal, start_url, max_steps) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(client)
        .bind(goal)
        .bind(start_url)
        .bind(max_steps as i64)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn list_sessions(
        &self,
        limit: i64,
        q: Option<&str>,
    ) -> sqlx::Result<Vec<SessionRow>> {
        let like = format!("%{}%", q.unwrap_or(""));
        let rows = sqlx::query(
            "SELECT * FROM browser_sessions WHERE goal LIKE ? OR IFNULL(site_host,'') LIKE ? ORDER BY created_at DESC LIMIT ?",
        )
        .bind(&like)
        .bind(&like)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.iter().map(session_row).collect())
    }

    pub async fn get_session(&self, id: &str) -> sqlx::Result<Option<SessionRow>> {
        let r = sqlx::query("SELECT * FROM browser_sessions WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        Ok(r.as_ref().map(session_row))
    }

    pub async fn steps(&self, id: &str) -> sqlx::Result<Vec<StepRow>> {
        let rows = sqlx::query("SELECT * FROM browser_steps WHERE session_id = ? ORDER BY seq")
            .bind(id)
            .fetch_all(&self.pool)
            .await?;
        Ok(rows
            .iter()
            .map(|r| StepRow {
                seq: r.get("seq"),
                action: r.get("action"),
                target_ref: r.get("target_ref"),
                description: r.get("description"),
                thought: r.get("thought"),
                url: r.get("url"),
                provider: r.get("provider"),
                model: r.get("model"),
                key_label: r.get("key_label"),
                tokens: r.get("tokens"),
                approval: r.get("approval"),
                ok: r.get::<i64, _>("ok") != 0,
                result: r.get("result"),
                screenshot: r.get("screenshot"),
                created_at: r.get("created_at"),
            })
            .collect())
    }

    pub async fn delete_session(&self, id: &str) -> anyhow::Result<bool> {
        let n = sqlx::query("DELETE FROM browser_sessions WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?
            .rows_affected();
        let dir = self.storage_dir.join(sanitize(id));
        if dir.exists() {
            let _ = tokio::fs::remove_dir_all(dir).await;
        }
        Ok(n > 0)
    }

    /// Sessions left RUNNING by a crash/restart become FAILED on boot.
    pub async fn fail_orphans(&self) -> sqlx::Result<u64> {
        Ok(sqlx::query(
            "UPDATE browser_sessions SET status='FAILED', summary=IFNULL(summary,'Daemon restart ho gaya'), updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE status IN ('RUNNING','WAITING_APPROVAL','WAITING_USER')",
        )
        .execute(&self.pool)
        .await?
        .rows_affected())
    }

    pub async fn grants(&self) -> sqlx::Result<Vec<Grant>> {
        let rows = sqlx::query("SELECT category, host FROM approval_grants")
            .fetch_all(&self.pool)
            .await?;
        Ok(rows
            .iter()
            .filter_map(|r| {
                let host: String = r.get("host");
                Some(Grant {
                    category: cat_from(r.get::<String, _>("category").as_str())?,
                    host: (!host.is_empty()).then_some(host),
                })
            })
            .collect())
    }

    pub async fn clear_grants(&self) -> sqlx::Result<u64> {
        Ok(sqlx::query("DELETE FROM approval_grants")
            .execute(&self.pool)
            .await?
            .rows_affected())
    }

    pub async fn blocklist(&self) -> sqlx::Result<(Vec<String>, i64)> {
        let r = sqlx::query("SELECT value, revision FROM settings WHERE key = 'blocklist'")
            .fetch_optional(&self.pool)
            .await?;
        Ok(match r {
            Some(r) => (
                serde_json::from_str(r.get::<String, _>("value").as_str()).unwrap_or_default(),
                r.get("revision"),
            ),
            None => (DEFAULT_BLOCKLIST.iter().map(|s| s.to_string()).collect(), 0),
        })
    }

    /// Optimistic-locked update (`expected_revision` must match), REA lesson 3.
    pub async fn set_blocklist(
        &self,
        list: &[String],
        expected_revision: i64,
    ) -> sqlx::Result<Option<i64>> {
        let value = serde_json::to_string(list).unwrap_or_else(|_| "[]".into());
        if expected_revision == 0 {
            let r = sqlx::query(
                "INSERT INTO settings (key, value, revision) VALUES ('blocklist', ?, 1) ON CONFLICT(key) DO NOTHING",
            )
            .bind(&value)
            .execute(&self.pool)
            .await?;
            return Ok((r.rows_affected() == 1).then_some(1));
        }
        let r = sqlx::query(
            "UPDATE settings SET value = ?, revision = revision + 1 WHERE key = 'blocklist' AND revision = ?",
        )
        .bind(&value)
        .bind(expected_revision)
        .execute(&self.pool)
        .await?;
        Ok((r.rows_affected() == 1).then_some(expected_revision + 1))
    }

    pub fn screenshot_path(&self, rel: &str) -> Option<PathBuf> {
        if rel.contains("..") || rel.starts_with('/') {
            return None;
        }
        Some(self.storage_dir.join(rel))
    }
}

fn sanitize(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect()
}

#[async_trait]
impl Ledger for Store {
    async fn append_step(&self, session_id: &str, rec: &StepRecord) {
        let r = sqlx::query(
            "INSERT OR IGNORE INTO browser_steps (id, session_id, seq, action, target_ref, description, thought, url, provider, model, key_label, tokens, approval, ok, result, screenshot) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
        )
        .bind(&rec.step_id)
        .bind(session_id)
        .bind(rec.seq as i64)
        .bind(&rec.action)
        .bind(&rec.target_ref)
        .bind(&rec.description)
        .bind(&rec.thought)
        .bind(&rec.url)
        .bind(&rec.provider)
        .bind(&rec.model)
        .bind(&rec.key_label)
        .bind(rec.tokens as i64)
        .bind(&rec.approval)
        .bind(rec.ok as i64)
        .bind(&rec.result)
        .bind(&rec.screenshot)
        .execute(&self.pool)
        .await;
        if let Err(e) = r {
            tracing::error!(error = %e, "append_step failed");
        }
    }

    async fn save_screenshot(
        &self,
        session_id: &str,
        seq: u32,
        shot: &Screenshot,
    ) -> Option<String> {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(&shot.data_base64)
            .ok()?;
        let ext = if shot.mime.contains("png") {
            "png"
        } else {
            "jpg"
        };
        let rel = format!("{}/{seq:04}.{ext}", sanitize(session_id));
        let path = self.storage_dir.join(&rel);
        if let Some(dir) = path.parent() {
            tokio::fs::create_dir_all(dir).await.ok()?;
        }
        tokio::fs::write(&path, bytes).await.ok()?;
        Some(rel)
    }

    async fn update_session(&self, session_id: &str, u: &SessionUpdate) {
        let r = sqlx::query(
            "UPDATE browser_sessions SET status = ?, steps_used = ?, tokens_used = ?, summary = COALESCE(?, summary), site_host = COALESCE(?, site_host), updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?",
        )
        .bind(u.status.as_str())
        .bind(u.steps_used as i64)
        .bind(u.tokens_used as i64)
        .bind(&u.summary)
        .bind(&u.site_host)
        .bind(session_id)
        .execute(&self.pool)
        .await;
        if let Err(e) = r {
            tracing::error!(error = %e, "update_session failed");
        }
    }

    async fn save_grant(&self, g: &Grant) {
        let _ = sqlx::query("INSERT OR IGNORE INTO approval_grants (category, host) VALUES (?, ?)")
            .bind(g.category.as_str())
            .bind(g.host.clone().unwrap_or_default())
            .execute(&self.pool)
            .await;
    }
}
