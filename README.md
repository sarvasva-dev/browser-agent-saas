# browser-agent-saas

AI browser agent (Muse / Claude-in-Chrome jaisa) — goal likho, agent page padh kar click / type / navigate karta hai,
sensitive actions (payment / submit / send / delete) par aapka approval leta hai. **Personal Mode v1**: sab local, apni API keys.

| Part | Kya hai | Status |
|---|---|---|
| [`backend/`](backend/) | Rust: `agent-core` (agent loop, LLM auto-switcher, TOON, redaction, policy) + `browser-agent` daemon (axum WS, SQLite, dashboard, demo pages) | ✅ 44 tests |
| [`extension/`](extension/) | Chrome/Edge MV3 (TypeScript): sidepanel, DOM snapshot, CDP real input, vision screenshot, approvals | ✅ real-Chromium e2e |
| [`android/`](android/) | Kotlin standalone app: WebView browser + on-device agent, ML Kit OCR, Keystore keys | ✅ 12 core tests · APK via CI |
| [`docs/`](docs/BROWSER_AGENT_COMPLETE.md) | Poori design doc (PRD, architecture, DFD, wireframes, REA) | v1.0 |

## Quick start (laptop + extension)

```bash
# 1. Daemon
cd backend
cp .env.example .env        # LOCAL_API_TOKEN=<openssl rand -hex 24>, NVIDIA_API_KEY / INFERWAY_API_KEY daalo
cargo run --release         # http://127.0.0.1:8787  (dashboard: /, demo: /demo/form)

# 2. Extension
cd ../extension
npm ci && npm run build     # dist/ banega
# chrome://extensions → Developer mode → Load unpacked → extension/dist
# Toolbar icon (ya Ctrl+Shift+Y) → sidepanel → token paste → Save & Connect
```
Pehla test: `http://127.0.0.1:8787/demo/form` kholo, sidepanel mein likho
*"Is form mein mera naam X, email x@example.com, country India bhar ke register kar do"* → Start.

## Phone (standalone)
`android/` ka APK install karo (GitHub Actions artifact `browser-agent-debug-apk`, ya `./gradlew assembleDebug`) →
Settings mein API key → goal likho → Start. Laptop ki zarurat nahi.

## Kaise kaam karta hai

```
Goal → observe (DOM snapshot, secrets redacted in-page) → LLM plans next action (TOON in, JSON out)
     → approval gate (PAYMENT/SUBMIT/SEND/DELETE; HOLD, kabhi auto-approve nahi)
     → act (CDP real mouse/keyboard · Android real touch) → verify → repeat
     → element nahi mila? vision: C1 local OCR (Akshar / ML Kit) → C2 cloud VLM → takeover
```
- **LLM auto-switcher**: fast tier → Inferway, deep tier → NVIDIA NIM, vision → NIM VL; har provider mein key pool, 429 par auto failover. Koi bhi OpenAI-compatible endpoint (`CUSTOM_*`: OpenRouter, Groq, Ollama).
- **Safety**: password/OTP/card values LLM tak kabhi nahi jaate; login/payment pages ke screenshots cloud VLM ko nahi; banking domain blocklist; max steps + token budget + loop guard; Esc / Takeover / Stop kabhi bhi.
- **History**: har step (model, key, tokens, approval, screenshot) local SQLite mein — dashboard / app History mein replay.

## Tests
```bash
cd backend && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
cd extension && npm run typecheck && npm run build   # + e2e/README.md (real Chromium)
cd android && ./gradlew testDebugUnitTest assembleDebug
```
