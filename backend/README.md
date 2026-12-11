# backend/ — Rust (Phase 0)

Backend **Rust** mein banega (decided 10 Dec 2026): axum + tokio + sqlx + PostgreSQL.

Spec-first flow (rust-anything skill): pehle `spec/SPEC.md` + cases banenge,
owner approve karega, phir code — `spec check` green hone par hi app "done" hoga.
MCP server bhi shuru mein wire hoga (skill Step 0, local-only).

Planned structure:
```
backend/
  Cargo.toml                 workspace: bin `browser-agent` + lib crates
  spec/                      rust-anything SPEC.md + cases/ + RULES.md
  src/
    main.rs                  axum server bootstrap
    ai/                      LLM client trait + prompt builders (DOM / Vision)
    auth/                    JWT verify, tenant extractor/resolver
    browser_agent/           sessions, steps, approvals, WS gateway, usage metering
    storage/                 local file store (screenshots/DOM snapshots)
    common/                  errors (thiserror), DTO validation
```

Design details: `../docs/BROWSER_AGENT_COMPLETE.md` dekho (Part 3 Architecture).
Sab secrets (DB URL, JWT secret, LLM keys) `.env` se aayenge — code mein kabhi hardcode nahi.
