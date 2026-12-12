-- Personal Mode v1 (single user, SQLite). [SaaS-later]: tenants + tenant_id.
CREATE TABLE IF NOT EXISTS browser_sessions (
  id          TEXT PRIMARY KEY,
  client      TEXT NOT NULL,
  goal        TEXT NOT NULL,
  status      TEXT NOT NULL DEFAULT 'RUNNING',
  site_host   TEXT,
  start_url   TEXT,
  summary     TEXT,
  steps_used  INTEGER NOT NULL DEFAULT 0,
  max_steps   INTEGER NOT NULL DEFAULT 30,
  tokens_used INTEGER NOT NULL DEFAULT 0,
  created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE INDEX IF NOT EXISTS idx_sessions_created ON browser_sessions(created_at DESC);

-- Append-only step ledger.
CREATE TABLE IF NOT EXISTS browser_steps (
  id          TEXT PRIMARY KEY,
  session_id  TEXT NOT NULL REFERENCES browser_sessions(id) ON DELETE CASCADE,
  seq         INTEGER NOT NULL,
  action      TEXT NOT NULL,
  target_ref  TEXT,
  description TEXT NOT NULL DEFAULT '',
  thought     TEXT NOT NULL DEFAULT '',
  url         TEXT,
  provider    TEXT,
  model       TEXT,
  key_label   TEXT,
  tokens      INTEGER,
  approval    TEXT NOT NULL DEFAULT 'NOT_REQUIRED',
  ok          INTEGER NOT NULL DEFAULT 0,
  result      TEXT,
  screenshot  TEXT,
  created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  UNIQUE (session_id, seq)
);

-- Persisted approval grants (SITE / ALWAYS). host '' = any site (ALWAYS).
CREATE TABLE IF NOT EXISTS approval_grants (
  category    TEXT NOT NULL,
  host        TEXT NOT NULL DEFAULT '',
  created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  PRIMARY KEY (category, host)
);

-- Small key/value settings (blocklist, ...) with optimistic revision.
CREATE TABLE IF NOT EXISTS settings (
  key         TEXT PRIMARY KEY,
  value       TEXT NOT NULL,
  revision    INTEGER NOT NULL DEFAULT 1
);
