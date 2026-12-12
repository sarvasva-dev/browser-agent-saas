# Extension E2E (real Chromium + real daemon + fake LLM)

```bash
node e2e/fake_llm.mjs &                       # OpenAI-compatible fake on :9911
# backend/.env: LOCAL_API_TOKEN=e2e-token-0123456789abcdef, CUSTOM_BASE_URL=http://127.0.0.1:9911/v1, CUSTOM_FAST_MODEL=fake, AKSHAR_URL=off
(cd ../backend && cargo run --release) &
npm run build && node e2e/run.mjs              # needs playwright (global or local)
```
Flow: demo form par password pehle se bhara jaata hai → agent naam/email/country/terms bharta hai →
Register par SUBMIT approval → "ONCE" → "Registration successful". Fake LLM har prompt check karta hai ki password kabhi aaya to nahi (`/stats` → `leaks: []`).
