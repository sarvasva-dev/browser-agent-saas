# browser-agent-saas

Muse-style AI browser agent — ek SaaS product jiska brain ek backend par chalta hai,
aur do clients usey chalate hain:

- **`extension/`** — Chrome/Edge MV3 extension (TypeScript): user's real logged-in browser ko CDP se drive karta hai
- **`android/`** — Android Native app (Kotlin + WebView): AI-controlled in-app browser
- **`backend/`** — **Rust** (axum + tokio + sqlx + PostgreSQL): agent loop, approvals, usage metering — spec-first flow (rust-anything), `spec check` hi done decide karega
- **`docs/BROWSER_AGENT_COMPLETE.md`** — ⭐ ek hi master file mein saari documentation (v1.0, frozen for build):
  Part 1 Pre-Build Checklist · Part 2 PRD · Part 3 Architecture · Part 4 Research · Part 5 DFD · Part 6 Wireframe Spec · Part 7 REA Teardown (Muse extension v2.1.75) · Appendix A Visual Wireframe · Appendix B Decision Log · Appendix C Changelog

## Kaise kaam karta hai (short)

User goal deta hai → backend plan banata hai → client page ka DOM snapshot (aur zarurat par screenshot)
bhejta hai → backend next action deta hai (click/type/navigate, pehle DOM `ref`, fail ho to vision coordinates)
→ sensitive actions (payment/submit/send) par user approval → repeat until done.

Passwords/OTPs/card numbers kabhi server/LLM ko nahi jate. Har query `tenantId`-scoped hai.

## Status

Documentation complete (v1.0 frozen) — `docs/BROWSER_AGENT_COMPLETE.md` padho pehle Part 1 (Pre-Build Checklist).
**Backend stack: Rust** (axum + sqlx + tokio).
Build Phase 0 (backend skeleton) shuru hoga jab Part 1 Final Gate green hoga — pehle open decisions confirm karke (PRD Section 14: LLM provider, pehla target flow, product name), phir spec-first flow: `rust-anything new backend/` → SPEC + cases → owner approve → code.
