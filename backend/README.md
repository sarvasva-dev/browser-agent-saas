# backend/ — Rust daemon + `agent-core`

```
backend/
  Cargo.toml                    workspace
  crates/agent-core/            agent loop, LLM auto-switcher + key pool, TOON, redaction, policy, Akshar C1 client
  crates/daemon/                `browser-agent` bin: axum WS gateway, SQLite ledger, REST, dashboard, demo pages
  spec/SPEC.md                  contract + case → test mapping
```

## Run

```bash
cd backend
cp .env.example .env            # LOCAL_API_TOKEN + at least one LLM key daalo
cargo run --release             # http://127.0.0.1:8787
```

- Dashboard: <http://127.0.0.1:8787/> (token paste karo) — sessions, step replay + screenshots, blocklist, saved approvals
- Demo pages: <http://127.0.0.1:8787/demo/form>, <http://127.0.0.1:8787/demo/canvas>
- Health: `curl http://127.0.0.1:8787/health`

## Done gate

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

## LLM router (Part 3 §10)
- Tiers: **fast** (chhota prompt) → Inferway first · **deep** (bada page / failure ke baad) → NVIDIA NIM first · **vision** (C2) → NIM VL
- Har provider mein comma-separated key pool; 429/402/5xx par key cooldown (Retry-After / exponential) aur next key/provider
- `CUSTOM_*` se koi bhi OpenAI-compatible endpoint (OpenRouter, Groq, Ollama)
- Har step ledger mein `provider`, `model`, `key_label`, tokens save hote hain
