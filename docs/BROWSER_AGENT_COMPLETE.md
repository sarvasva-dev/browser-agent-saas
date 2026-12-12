---
title: Browser Agent SaaS — Complete Documentation
project: browser-agent-saas
version: "1.0"
status: frozen-for-build
date: 2026-12-10
stack: Rust
---

# Browser Agent SaaS — Complete Documentation

> **Ye ek hi master file hai** — is project ki saari documentation isi mein hai.
> **Build gate pehle padho:** Part 1 (Pre-Build Checklist) sab green hone ke baad hi Phase 0 shuru hoga. Usse pehle code nahi likha jayega.

- Project: `Desktop/Projects/browser-agent-saas/`
- Date: 10 Dec 2026
- Version: **1.0 (Frozen for Build)** — Backend stack: **Rust** (axum + tokio + sqlx)
- Status: Documentation phase complete — code not started (spec-first flow, rust-anything skill)
- Doc set: Part 1 Checklist · Part 2 PRD · Part 3 Architecture · Part 4 Research · Part 5 DFD · Part 6 Wireframe Spec · Part 7 REA Teardown · Appendix A Visual Wireframe

## Contents

- [Part 1: Pre-Build Checklist](#part-1-pre-build-checklist)
- [Part 2: PRD](#part-2-prd)
- [Part 3: Architecture](#part-3-architecture)
- [Part 4: Research](#part-4-research)
- [Part 5: DFD](#part-5-dfd)
- [Part 6: Wireframe Spec](#part-6-wireframe-spec)
- [Part 7: REA Reverse-Engineering — Muse Browser Extension (v2.1.75)](#part-7-rea-reverse-engineering--muse-browser-extension-v2175)
- [Appendix A: Visual Wireframe](#appendix-a-visual-wireframe)
- [Appendix B: Decision Log](#appendix-b-decision-log)
- [Appendix C: Changelog](#appendix-c-changelog)

## Kaise padhein

1. **Part 1** — Pre-Build Checklist: build se pehle kya-kya confirm hona hai (decisions, environment, gates). Ye sabse pehle. **Backend stack ab Rust hai** (axum + sqlx + tokio) — checklist Section 6 updated hai.
2. **Rust decision (10 Dec):** Backend Rust mein banega. Workflow spec-first hai — `rust-anything new` se SPEC.md + cases likhenge, tum approve karoge, phir `spec check` green hone par hi app "done" hoga. Ek MCP server bhi saath banayenge (skill ka Step 0 — MCP wiring).
3. **Part 2** — PRD: product kya hai, kiske liye hai, requirements (FR-*), journeys, metrics, risks.
4. **Part 3** — Architecture: system design — backend, extension, Android, protocol, security.
5. **Part 4** — Research: browser automation research notes (CDP, MV3 traps, frameworks, Android study, Muse lessons).
6. **Part 5** — DFD: data flow diagrams (Level 0/1/2 + approval flow) aur data dictionary.
7. **Part 6** — Wireframe Spec: 13 screens ka layout spec, states, interactions.
8. **Part 7** — REA reverse-engineering: Muse extension v2.1.75 ka evidence-backed teardown (CDP methods, WASM core, Noise tunnel, 26 internal endpoints) aur hamare design ke liye lessons.
9. **Appendix A** — Visual Wireframe ka HTML source: isko `.html` file mein save karke browser mein kholo to saari screens dikhengi.
10. **Appendix B/C** — Decision log aur changelog (documentation kayde ke liye).

## Scope — PERSONAL MODE v1 (LOCKED 11 Dec 2026)

Ye owner ka **personal project** hai, public SaaS nahi. **v1 = ek user, apna device, apni keys.** Part 2/3/5/6 mein jahan multi-tenant, roles, plans, billing, JWT ya signed-token likha hai, wo **`[SaaS-later]`** hai: v1 mein **nahi banega**, bas design future ke liye rakha hai (ek tenant_id column jodna kaafi hoga).

| v1 mein RAKHO | v1 mein NAHI (`[SaaS-later]`) |
|---|---|
| Password/OTP/card fields LLM ko kabhi nahi (client-side redact) | Multi-tenant, workspaces, roles (Operator/Admin/Viewer) |
| Payment/submit/delete/send par approval gate (agent galti + prompt-injection se bachav) | JWT + refresh tokens, signed URLs, tenant-prefix paths |
| API keys sirf `.env` (laptop) / Keystore (phone), kabhi hardcode/log nahi | Plan limits, usage billing/dashboard, pricing |
| `maxSteps` + token budget + loop guard (free quota bachane ko) | Admin domain allowlist UI, seats |
| Server `127.0.0.1` par bind; laptop↔extension ke liye ek local shared token | Postgres, S3/cloud, hosted deployment |
| Step ledger (append-only) + screenshots local disk par | Beta/external users |
| Chhoti sensitive-domain blocklist (banking etc.), user edit kar sake | |

**DB (v1): SQLite** — laptop daemon aur phone dono par (`agent-core` ledger). Postgres sirf SaaS-later; isse "dev DB" setup gate hat gaya. **Auth (v1):** laptop par ek static local token (`.env` `LOCAL_API_TOKEN`) jo extension aur daemon share karte hain; phone par koi auth nahi (standalone).


## Project Layout

```
browser-agent-saas/
├── README.md                    project overview
├── docs/
│   └── BROWSER_AGENT_COMPLETE.md   ← ye file (Part 1-7 + Appendix A)
├── extension/                   Chrome/Edge MV3 extension (Phase 1)
├── android/                     Android Native app (Phase 2)
└── backend/                     Rust backend (Phase 0): axum + sqlx + tokio
    ├── Cargo.toml               workspace (api + shared crates)
    ├── src/                     axum server: gateway, agent loop, approvals
    └── spec/                    rust-anything SPEC + approved cases
```



---

# Part 1: Pre-Build Checklist

## Pre-Build Checklist — Browser Agent SaaS

> **Status: BUILD NAHI HOGA jab tak ye checklist green na ho.**
> Ye file build se pehle poora hona chahiye. Har phase ke checkboxes tick hote jayenge; final gate (Section 9) sab green hone par hi Phase 0 shuru hoga.
> Related: `PRD (Part 2)` §14 (open decisions) · `Architecture (Part 3)` · `Research (Part 4)` · `DFD (Part 5)` · `Wireframe Spec (Part 6)`

- Project: `Desktop/Projects/browser-agent-saas/`
- Date started: 10 Dec 2026
- Rule: `[ ]` = baaki hai · `[x]` = ho gaya (evidence ke saath) · `[!]` = blocked (reason likho)

---

### 1. Product Decisions (PRD §14) — SABSE PEHLE

- [x] **LLM provider final — DECIDED 10 Dec: NVIDIA NIM (OpenAI-compatible)** — Continue jaisa customizable config: base URL `https://integrate.api.nvidia.com/v1`, DOM + vision models alag, `.env` se switch. Vision-capable model mandatory.
- [x] **LLM API key kaise ayegi** — owner `.env` mein dega (`nvapi-...`); code mein kabhi hardcode nahi (AGENTS rule 6). Template: `backend/.env.example`
- [x] **Scope final — DECIDED: fully universal** — koi fixed flow/site nahi; form fill/booking/scraping sab dynamic goal-based.
- [x] **Test site decide — DECIDED: apni demo sites** — form-fill demo page (J1) + canvas test page (J3); koi third-party dependency nahi.
- [x] **Product name — DEFAULT LOCKED:** working title `browser-agent-saas`; final brand name Phase 4 se pehle (build gate unblock ke liye ye kaafi hai).
- [x] **Pricing packaging — DEFERRED to Phase 4 gate:** numbers SaaS hardening se pehle final honge (Muse Free/$20/$100 sirf reference).
- [x] **Beta tenants — DEFAULT LOCKED:** shuru mein sirf owner ka apna workspace; external beta Phase 4 gate par.

### 2. Documentation Review (base docs)

- [x] `docs/Architecture (Part 3)` — design: hybrid DOM+Vision, agent loop, protocol, security, phases
- [x] `docs/Research (Part 4)` — CDP/MV3/Android research, framework comparison, Muse lessons
- [x] `docs/PRD (Part 2)` — requirements (FR-A/S/L/P/T/H/U/B), journeys J1–J5, metrics, risks
- [x] `docs/DFD (Part 5)` — Level 0/1/2 + approval flow + data dictionary
- [x] `docs/Wireframe Spec (Part 6)` — 13 screens ki layout spec + states matrix
- [x] `docs/Visual Wireframe (Appendix A)` — visual mockup page (browser mein kholke layout feel check karo)
- [ ] **Owner review** — upar wale docs owner ne padh liye hon (khaas kar PRD §1, §6 phases, §14 decisions)

### 3. Environment — TICKED BY ACTUAL CHECK (10 Dec 2026)

- [x] **bun 1.4.4** installed — toolchain `bun run/check/test` ready
- [x] **Node v26.13.1** installed (engines `>=20` satisfy)
- [x] **git** installed (`/usr/bin/git`)
- [x] **npx** available
- [x] **JDK 21.0.6 (Temurin)** — Android build ke liye ready
- [x] **Android SDK present** (`~/Android/Sdk` + `~/.android-sdk`): build-tools, cmdline-tools, platforms, platform-tools
- [x] **PostgreSQL running** — `pg_isready`: "accepting connections" on 5432 (psql/pg_ctl local bin mein)
- [x] **Brave browser installed** (`/usr/bin/brave`) — Chromium-based, extension dev/testing ke liye usable; Chrome bhi hoga to best (MV3 `debugger` API same dono mein)

#### Baaki environment checks (build se pehle)

- [ ] `adb` PATH mein add — binary present hai (`~/Android/Sdk/platform-tools/adb`), sirf PATH mein nahi hai. Fix (owner khud karega, `.zshrc`/`.bashrc` mein ya project `scripts/` se):
  ```bash
  export PATH="$HOME/Android/Sdk/platform-tools:$PATH"
  adb --version   # verify
  ```
  Phase 2 gate (Android MVP) se pehle.
- [ ] Android **emulator ya physical device** decide — WebView CDP debugging ke liye (Phase 2). Recommendation: emulator pehle (fast iteration), physical device real-user verification ke liye.
- [ ] Chrome browser available confirm (Brave chal jayega, lekin `chrome.debugger` warning banner behavior Chrome par verify karna padega)
- [x] **DB: SQLite (v1)** — koi server/DB user setup nahi; file `LOCAL_STORAGE_DIR/agent.db`. `[SaaS-later]`: PostgreSQL (purana gate item hat gaya)
  ```sql
  CREATE USER browser_agent WITH PASSWORD '<owner-dega>';
  CREATE DATABASE browser_agent_dev OWNER browser_agent;
  ```
- [x] **Storage Policy — DECIDED: 100% LOCAL-FIRST (ZERO CLOUD)** — No AWS S3. Screenshots, DOM snapshots, session replay data, aur audit logs sab local device filesystem par save honge (Local disk path e.g. `data/screenshots/{tenant_id}/{session_id}/`).
- [ ] `.env` file banayi (keys owner dega): `DATABASE_URL`, `JWT_SECRET`, LLM key, LOCAL_STORAGE_PATH — **code mein kabhi hardcode nahi**. Template `.env.example` (values ke bina) repo mein hoga.

### 4. Architecture Lock-In (code se pehle)

- [x] **Backend stack: RUST (DECIDED 10 Dec)** — axum (HTTP/WS) + tokio (runtime) + sqlx (SQLite v1) + serde (JSON) + reqwest (LLM provider calls). Muse ka browser-broker bhi Rust tha — proven choice
- [ ] **Multi-tenancy model** — `tenantId` (workspace) har query par; roles Admin/Operator/Viewer
- [ ] **Shared protocol freeze** — `session.create / observe.dom / observe.vision / step.result / approval.reply / takeover` aur server actions (`action.dom / vision_click / navigate / session.done`) — DFD data dictionary ke hisaab se
- [ ] **Element ref format** — super-selector style: `{frameId, backendNodeId, bbox, stableOrdinal}` (RESEARCH §7)
- [ ] **Security gates lock** — password client-side redact, sensitive domains default block, approval HOLD (no auto-approve), screenshot files sirf authenticated endpoint se (koi public URL nahi)
- [ ] **Retry budget** — 2 DOM tries → 1 vision try → takeover; `maxSteps` default 30 (plan-wise)
- [ ] **MV3 state strategy** — `chrome.storage.session` persist + WS reconnect par debugger preserve (RESEARCH §2 traps)

### 5. Repo & Project Hygiene

- [x] **`git init` + first commit** — DONE 10 Dec 2026 (commit `7d182b7` "docs: master documentation v1.0 frozen for build")
- [x] `.gitignore` — DONE (`node_modules/`, `.env`, `dist/`, Android `build/` + `.gradle/`, extension `dist/`, `target/`)
- [x] Folder structure same rakha hai — `extension/` · `android/` · `backend/` · `docs/` (README skeletons already present)
- [x] Koi purani/duplicate files nahi — sirf 5 READMEs + docs/ abhi tak
- [x] Rust: `cargo fmt/clippy/test` + rust-anything `spec check` hi verification gate honge Phase 0 se (bun scripts ab lagu nahi — backend Rust hai) — Part 3 §3 mein lock

### 6. Backend Pre-Build — RUST (Phase 0 ke liye ready)

- [x] **Rust toolchain ready** — rustc/cargo 1.100, rust-anything CLI installed (spec-first flow ready)
- [ ] sqlx schema review — `BrowserSession`, `BrowserStep` (SQLite, single-user). `[SaaS-later]`: Tenant/User/domain policy/usage models
- [ ] Migration strategy — sqlx-cli migrations (dev) — DB connection `.env` se
- [ ] Auth approach lock — v1: static `LOCAL_API_TOKEN` + `127.0.0.1` bind. `[SaaS-later]`: JWT + refresh, tenant resolver
- [ ] WebSocket gateway plan — axum `ws` `/browser-agent` (laptop extension ↔ daemon), local token check on upgrade. Android: gateway nahi (standalone)
- [ ] LLM client abstraction — provider switchable trait (reqwest): DOM prompt builder + Vision prompt builder alag
- [ ] Step/token budget design — atomic UPDATE (`steps_used + 1 ... RETURNING`), per-session `max_steps`/token cap. `[SaaS-later]`: per-plan limits table
- [ ] **spec-first flow (rust-anything):** `rust-anything new backend/` se SPEC.md bane — main() pehle failing cases likhega, tum `spec approve` karoge, `spec check` green = done. MCP server bhi shuru mein wire hoga (skill Step 0)

### 7. Extension Pre-Build (Phase 1 ke liye ready)

- [ ] Manifest plan — MV3, permissions: `tabs`, `scripting`, `debugger`, `storage`, `sidePanel` (least privilege)
- [ ] Offscreen document plan — DOM-heavy kaam yahan (service worker mein DOM nahi hota)
- [ ] Content-script DOM extractor spec — sirf interactive elements, password redact, ref tagging
- [ ] CDP bridge gating — content script pehle, `chrome.debugger` sirf real events ke liye; attach lifetime chhoti
- [ ] Sidepanel screens — WIREFRAME S1–S5 ke hisaab se (goal, running timeline, approval modal, summary)
- [ ] Service-worker resilience test cases likhe honge — 30s idle death, WS drop par rehydrate

### 8. Android Pre-Build (Phase 2 ke liye ready)

- [ ] App structure plan — Kotlin + WebView: `MainActivity`, `BrowserViewModel`, `DomBridge`, `VisionCapture`, `AgentEngine` + `LlmClient` (standalone, backend nahi), `ApprovalSheet`
- [ ] WebView debugging ON (`setWebContentsDebuggingEnabled(true)`) — dev builds mein; production policy alag decide hogi
- [ ] Touch strategy — JS injection (DOM actions) + `MotionEvent` synthesize (vision/gesture-sensitive)
- [ ] Foreground service plan — background tasks + completion notification (S7)
- [ ] **AccessibilityService NAHI use karna hai** — Play policy risk (PRD N1); own-WebView + CDP/DOM path hi use hoga
- [ ] Gradle wrapper + SDK versions pin karna hoga (platforms SDK present hai)

### 9. FINAL GATE — Build Tabhi Shuru Hoga Jab

- [x] Section 1 ke saare decisions tick (LLM provider NIM + Continue-style config, universal scope, demo verify, name/pricing/beta defaults) — DONE 10 Dec
- [ ] Section 2 owner review tick
- [ ] Section 3 baaki checks tick (DB ready, `.env` ready, adb/device decide)
- [x] Section 5 git init + first commit tick — DONE (`7d182b7`)
- [ ] Sections 4, 6, 7, 8 ke lock-in items owner ke saath review tick

**Gate green hote hi → Phase 0 (backend skeleton) shuru.** Uske baad har phase (1 Extension MVP → 2 Android MVP → 3 Vision → 4 Hardening) ke apne verification hain (PRD §6/§13).

#### Machine-verifiable gate (build shuru hone se pehle ye block green hona chahiye)

```yaml
gate:
  product_decisions: done         # NIM + Continue-style config, universal, demo verify, name/pricing/beta defaults (10 Dec)
  owner_doc_review: pending       # Part 2/3/6 owner ne padhe hon
  env_ready: pending              # .env + (Phase 2 ke liye adb/device)
  git_ready: done                 # git init + first commit 7d182b7
  architecture_lock_review: pending  # Sections 4, 6, 7, 8 owner review
  build_allowed: false            # sirf tab true jab upar sab done hon
```

> Gate check script Phase 0 mein `scripts/` mein hoga (ya `spec check` ke saath) — abhi ye block manually tick hoga, aur `build_allowed: false` jab tak sab `done` na hon.

---

### Notes / Blockers (yahan likho jab koi item atke)

- <!-- example: LLM provider decision pending — owner se API key milte hi tick hoga -->



---

# Part 2: PRD

## PRD — Browser Agent SaaS

| Field | Value |
|---|---|
| Product | Browser Agent SaaS (working title — final name TBD) |
| Version | 0.1 (Draft) |
| Date | 10 Dec 2026 |
| Status | Design / Documentation phase — code not started |
| Clients | Chrome/Edge Extension (MV3) + Android Native App (Kotlin/WebView) |
| Backend | **Rust** (axum + tokio + sqlx + SQLite v1; Postgres `[SaaS-later]`) (isi repo ka `backend/`) — spec-first, rust-anything flow |
| Related docs | `Architecture (Part 3)` · `Research (Part 4)` · `DFD (Part 5)` · `Wireframe Spec (Part 6)` |

---

### 1. Executive Summary

#### 1.1 Problem

Roz ke bahut se kaam web browser mein baar-baar manual steps se hote hain — forms bharna, dashboards par data check karna, booking/purchase flows, portal par report nikalna, price/availability monitor karna. Ye kaam:

- Repetitive aur time-taking hain, lekin har site ka layout alag hone ki wajah se simple scripts (fixed selectors) toot jaati hain.
- Ek hi kaam desktop Chrome, phone, email aur calendar jaise kai apps mein faila hota hai — insaan ko beech mein baar-baar context switch karna padta hai.
- Full automation risky hai: payment, submit, delete jaise actions par insaan ki approval zaroori hai, aur passwords/OTPs AI ko kabhi dikhne nahi chahiye.

#### 1.2 Solution

Ek **goal-based AI browser agent**, jo SaaS product ke roop mein milega:

- User sirf **goal** likhta hai (jaise: "is form mein ye details bhar do" ya "is product ki price check karke batao").
- Agent khud plan banata hai, web page par move karta hai, aur step-by-step kaam poora karta hai — **DOM/CDP control pehle, Vision fallback baad mein** (hybrid approach).
- Sensitive actions (payment, submit, send, delete) par **approval gate** — user bina approve kiye kuch final nahi hota.
- User kabhi bhi **takeover** karke control wapas le sakta hai.
- Ek hi backend brain, do clients: **Browser Extension** (user ke real logged-in Chrome mein) aur **Android App** (AI-controlled in-app browser phone par).
- Har session har step ke saath **activity log** mein record hota hai — tenant-wise isolated, audit-ready.

#### 1.3 Positioning

| Product | Type | Hamara fark |
|---|---|---|
| Meta Muse | Consumer personal agent (WhatsApp/app) | Consumer product hai; hum **SaaS/multi-tenant** hain — workspace, roles, plan limits, audit log |
| Claude in Chrome / built-in browser | Single-vendor browser tool | Hum extension + Android dono, apne backend par |
| browser-use / Stagehand | Developer frameworks/libraries | Ye tools hain jinpar products bante hain; hum **ready-to-use product** hain end users/teams ke liye |
| Skyvern | Vision-first RPA platform | Vision-only conservative hai; hum **DOM-first + Vision fallback** hybrid follow karte hain |

---

### 2. Product Vision & Principles

**Vision:** Koi bhi team member bina technical knowledge ke, sirf goal bolkar, browser ke repetitive kaam agent se karwa sake — poori transparency aur control ke saath.

**Principles:**

1. **Goal do, agent kare** — user ko selectors, scripts ya steps nahi likhne. Sirf maksad batana hai.
2. **Insaan hamesha control mein** — approval gates, takeover, stop. Agent kabhi khud se paisa nahi bhejta, final submit nahi karta.
3. **Passwords AI ko nahi** — credentials client device par hi rehte hain; LLM/server ko password, OTP, card number kabhi nahi jata.
4. **Har step visible hai** — live status, step ledger, screenshots. Koi "black box" kaam nahi.
5. **Ek brain, har jagah** — extension ho ya phone, agent loop ek hi hai; user experience consistent rehta hai.
6. **Fail fast, haath wapas do** — agent atak jaye to loop mein phanse bina control user ko de diya jaye.

---

### 3. Goals & Non-Goals

#### 3.1 Goals (MVP ke liye)

- G1: Extension se logged-in websites par multi-step goals complete karna (form fill, navigate, extract).
- G2: Android app se WebView browser mein wahi goals complete karna.
- G3: DOM fail hone par Vision fallback se kaam aage badhana.
- G4: Har sensitive action par approval + har session ka complete audit trail.
- G5 `[SaaS-later]`: Multi-tenant SaaS foundation — tenant isolation, usage metering, plan-based limits. (v1 mein nahi — Personal Mode)
- G6: Background tasks — app band ho to bhi scheduled/monitor tasks chalti rahein (Android foreground service / extension service worker).

#### 3.2 Non-Goals (MVP mein nahi)

- N1: Native mobile apps ko control karna (sirf WebView browser hai; AccessibilityService cross-app control V2 scope hai — Play policy risk ki wajah se pehle nahi).
- N2: CAPTCHA khud solve karna — challenge aaye to user takeover (Skyvern-style auto-solve V2 mein evaluate hoga, legal/policy check ke baad).
- N3: Banking/medical/financial-account automation by default — sensitive domains default block.
- N4: Apna LLM model train karna — existing/provider LLM API hi use hogi (provider decision pending, Section 14).
- N5: iOS app MVP mein nahi (Android pehle; iOS WebView/CDP limits alag hain).

---

### 4. Target Users & Personas

#### Persona A — Workspace Owner / Admin (Tenant Admin)

- Apni company/team ke liye product setup karta hai.
- Domain allowlist/blocklist, approval defaults, plan aur seats manage karta hai.
- Team ki activity audit karna chahta hai (kisne kya task chalaya, kya approve kiya).
- **Key needs:** security controls, tenant data isolation, activity log, usage visibility.

#### Persona B — Operator (Roz ka user)

- Sales ops / support / admin / back-office ka kaam karne wala team member.
- Roz browser mein repetitive tasks karta hai (form entries, portal checks, data copy).
- Technical nahi hai — sirf goal likhna chahta hai, live dekhna chahta hai agent kya kar raha hai.
- **Key needs:** simple goal input, live step progress, ek tap mein Stop/Takeover, scone clear summary jab task khatm ho.

#### Persona C — Auditor / Viewer (Read-only)

- Manager ya compliance role; tasks khud nahi chalata, sirf history/screenshots dekhta hai.
- **Key needs:** session replay, step-by-step ledger, screenshots, approval records.

---

### 5. Jobs To Be Done (JTBD)

| # | Job | Persona |
|---|---|---|
| J1 | "Main goal likhun aur agent website par form bhar de, par final submit se pehle mujhse poochhe" | Operator |
| J2 | "Main phone par browser kholun aur agent se price/availability check karwaun, app band karke bhi result mile" | Operator |
| J3 | "Main decide karun kaun si websites par agent chal sakta hai aur kaun si par nahi" | Admin |
| J4 | "Main har task ki recording dekh sakun — agent ne kya click kiya, kab approval diya" | Auditor/Admin |
| J5 | "Main plan ke hisaab se usage limit dekhun taaki bill surprise na aaye" | Admin |
| J6 | "Agent atke to main turant control le kar khud woh step kar dun, task wahin se aage badhe" | Operator |

---

### 6. Scope & Release Phases

#### Phase 0 — Backend Foundation (RUST)

- sqlx models (`Tenant`, `User`, `BrowserSession`, `BrowserStep`, approval/usage tables) — compile-time checked queries
- Rust modules (`browser_agent`): sessions, steps, approvals, axum WebSocket gateway, protocol types (serde)
- Auth (JWT `jsonwebtoken` + refresh) + tenant resolver axum extractor; har query `tenant_id`-scoped
- **spec-first:** `rust-anything new backend/` — SPEC.md + cases likhenge, owner approve karega, `spec check` decided karega done
- Verification: `cargo fmt --check` + `cargo clippy -D warnings` + `cargo test` + rust-anything `spec check` green, tenant-isolation tests

#### Phase 1 — Extension MVP (P0)

- MV3 extension: sidepanel (goal input, live steps, Approve/Deny, Stop/Takeover)
- Content-script DOM snapshot + element `ref` tagging; CDP (`chrome.debugger`) real mouse/keyboard events
- Ek real site flow end-to-end: goal → navigate → form fill → approval → submit → summary
- Password fields client-side redact (kabhi backend nahi)

#### Phase 2 — Android MVP (P0)

- Kotlin app: WebView browser, address bar, `DomBridge` (JS injection snapshot + refs), OkHttp WebSocket client
- Approval bottom sheet; foreground service for background tasks
- Same goal flow phone par end-to-end

#### Phase 3 — Vision Fallback (P1)

- Screenshot capture dono clients mein (extension `captureVisibleTab`, Android WebView bitmap)
- DOM 2 tries fail → vision coordinates click → verify
- Canvas/custom-button wali test site par verification

#### Phase 4 — Hardening & SaaS Polish (P1)

- Usage metering + plan limits; domain allowlist UI
- Activity log UI (web dashboard) + session replay with screenshots
- E2E journey tests + cross-tenant isolation tests
- Onboarding flow (extension connect, phone pairing)

#### Future (V2+)

- Scheduled/monitor tasks (price watch, daily checks) Muse-style
- Site-specific adapters (jin sites par DOM/vision dono struggle karein)
- Multi-tab / cross-app orchestration
- iOS app

---

### 7. Functional Requirements

Priority: **P0** = MVP ke liye zaroori · **P1** = MVP ke right baad · **P2** = future.

#### 7.1 Auth & Tenancy

| ID | Requirement | Priority |
|---|---|---|
| FR-A1 | User JWT se login hota hai; har request par `tenantId` resolve hota hai | P0 |
| FR-A2 | Har DB query `tenantId` filter ke saath — cross-tenant session/step access impossible | P0 |
| FR-A3 | Roles: Admin, Operator, Viewer — Viewer sirf read kar sakta hai | P0 |
| FR-A4 | Extension/Android connect par device/session token issue hota hai, revocable by Admin | P0 |

#### 7.2 Session Management

| ID | Requirement | Priority |
|---|---|---|
| FR-S1 | Operator goal likh kar session start karta hai (extension sidepanel ya Android browser se) | P0 |
| FR-S2 | Session states: `RUNNING`, `WAITING_APPROVAL`, `DONE`, `FAILED`, `TAKEN_OVER`, `STOPPED` | P0 |
| FR-S3 | Har session par `maxSteps` limit (default 30, plan-wise configurable) — limit par agent gracefully rukta hai | P0 |
| FR-S4 | Session timeout: koi response na aaye to task fail-fast with clear reason | P0 |
| FR-S5 | User kabhi bhi Stop kar sakta hai (sidepanel button / Esc / tab switch / Android Stop) | P0 |
| FR-S6 | Session summary jab task khatm ho — kya hua, kya bacha, screenshots ke saath | P0 |

#### 7.3 Agent Loop & Browser Control

| ID | Requirement | Priority |
|---|---|---|
| FR-L1 | Loop: Observe (snapshot) → Plan (LLM) → Approval Gate → Act → Verify → repeat | P0 |
| FR-L2 | DOM snapshot: sirf interactive elements, har element ko stable `ref` (super-selector style: frame + backendNodeId + bbox + ordinal) | P0 |
| FR-L3 | Actions: CLICK, TYPE, SELECT, SCROLL, NAVIGATE; har step par ≤5 actions batch, page-changing action last | P0 |
| FR-L4 | Har action ke baad verify — naya snapshot, success/failure detection, fail par bounded retry (max 2) | P0 |
| FR-L5 | DOM 2 tries fail → Vision fallback: screenshot → coordinates click → verify | P1 |
| FR-L6 | Vision bhi fail → automatic takeover prompt (loop mein na atke) | P1 |
| FR-L7 | Event-driven re-observe: page khud badle (popup, redirect) to state refresh ho | P1 |
| FR-L8 | LLM ko arbitrary CSS/XPath/URL invent karne ki permission nahi — sirf tool schema ke andar `ref` select karta hai | P0 |

#### 7.4 Approvals & Safety

| ID | Requirement | Priority |
|---|---|---|
| FR-P1 | Sensitive actions (payment, final submit, send, delete, download-sensitive) par mandatory approval | P0 |
| FR-P2 | Approval options: Allow once / for this task / for this site / Always allow / Deny | P0 |
| FR-P3 | Approval request mein action preview dikhe — kya hoga, kis site par, kis element par | P0 |
| FR-P4 | Agar user defined time mein approve/deny na kare to action hold rahe (khud proceed na ho) | P0 |
| FR-P5 | Domain policy: payment/banking/medical domains default block; Admin allowlist/blocklist manage kare | P0 |
| FR-P6 | Password/OTP/card fields snapshot se client-side redact — LLM/server ko kabhi nahi jaate | P0 |
| FR-P7 | Prompt-injection guardrails: page ke andar chhupe instructions ko agent follow na kare (site content ≠ user instruction) | P1 |

#### 7.5 Takeover & Human-in-the-Loop

| ID | Requirement | Priority |
|---|---|---|
| FR-T1 | User takeover kar sakta hai — page par click / Esc / Stop button; control turant user ke haath | P0 |
| FR-T2 | Takeover ke baad user khud step kare, phir "resume" dabaye to agent naye snapshot se aage badhe | P1 |
| FR-T3 | Login/2FA points par agent khud ruk kar user ko bulata hai (user khud login kare) | P0 |

#### 7.6 History, Audit & Replay

| ID | Requirement | Priority |
|---|---|---|
| FR-H1 | Har session ki step-by-step ledger (seq, action, target, approval, result, timestamp) — append-only | P0 |
| FR-H2 | Web dashboard mein sessions list (tenant-scoped, filter by user/site/status/date) | P1 |
| FR-H3 | Session detail: steps timeline + har step ka screenshot (local disk, authenticated endpoint se serve) | P1 |
| FR-H4 | Activity log Operator/Admin/Viewer ko unke role ke hisaab se dikhe | P1 |

#### 7.7 Usage, Plans & Limits `[SaaS-later]` (v1: sirf per-session maxSteps/token budget)

| ID | Requirement | Priority |
|---|---|---|
| FR-U1 | Har session steps/tokens ke hisaab se meter hota hai | P0 |
| FR-U2 | Plan-wise limits (free/paid tiers) — limit khatm hone par banner + graceful stop | P1 |
| FR-U3 | Usage dashboard: aaj/maheene ke steps, remaining allowance, warning before exhaustion (Muse-style meter) | P1 |

#### 7.8 Background & Scheduled Tasks

| ID | Requirement | Priority |
|---|---|---|
| FR-B1 | Android par task foreground service se chalta hai — app background ho tab bhi progress + completion notification | P1 |
| FR-B2 | Extension service worker restart-resilient: state `chrome.storage.session` mein persist, restart par rehydrate | P0 |
| FR-B3 | Scheduled/monitor goals (daily price watch type) | P2 |

---

### 8. Non-Functional Requirements

#### Security

- Tenant isolation har layer par (DB filter, WebSocket session ownership har step par re-check, local storage tenant-prefix paths).
- WebSocket connect par JWT verify; device tokens revocable.
- Screenshots: local disk par (`LOCAL_STORAGE_DIR`), sirf authenticated backend endpoint se serve; short-lived signed token (≤15 min) replay/preview ke liye. Koi cloud bucket nahi.
- Secrets sirf `.env` se — code mein kabhi hardcode nahi.
- Step ledger append-only — tamper-evident audit trail.

#### Privacy

- Passwords, OTPs, card numbers kabhi device se bahar nahi jate (client-side redact before snapshot).
- Page snapshot mein sirf interactive elements ka data jata hai, poora raw HTML nahi (token + privacy dono ke liye).
- Cookies/login sessions device par hi rehte hain (extension profile / WebView profile) — server par upload nahi hote.

#### Performance

- DOM observe→action round-trip target: ≤2s typical (snapshot small, refs stable).
- Screenshot vision step target: ≤4s (capture + upload + model).
- Pre-warm strategy: extension service worker ready state; Android WebView pre-loaded.

#### Reliability

- Bounded retries har jagah (max 2 per step), exponential backoff, clear failure reason user ko.
- MV3 service worker death / WebSocket blip par debugger session preserve — reconnect par re-announce.
- Page crash / navigation change par session state consistent (verify step pakadta hai).

#### Concurrency (SaaS standard)

- Step append atomic with unique `(sessionId, seq)` — duplicate step impossible.
- Usage increment atomic (DB-level), koi `find → compute → update` nahi.
- Ek user ke multiple sessions parallel chal sakte hain; per-session loop independent.

#### Observability

- Har step: action, latency, model tokens, result — metrics + logs.
- Task success/failure rate, takeover rate, vision-fallback rate dashboards ke liye data ready.

---

### 9. UX Principles

- **Mobile-first:** Android par 48px touch targets, thumb-zone CTAs; extension sidepanel compact lekin saaf.
- **Live transparency:** "Kya ho raha hai" har pal dikhe — status text ("Page dekh raha hai…", "Form bhar raha hai…", "Approval chahiye").
- **Warm, light editorial theme** — dark neon AI-slop nahi; saaf light UI, tangible proof (screenshots) ke saath.
- **Errors mein bhi raasta:** har failure screen par "Dobara try karo / Khud karo (Takeover) / Band karo" — dead-end nahi.
- Desktop container `max-w-7xl` dashboard ke liye; mobile par single-column flow.

---

### 10. Key User Journeys (MVP Acceptance)

#### J1 — Extension form-fill with approval (P0)

1. Operator logged-in site kholta hai → sidepanel mein goal likhta hai.
2. Agent navigate karta hai, DOM snapshot leta hai, form fields `ref` se bharta hai.
3. Submit se pehle approval aata hai → Operator preview dekh kar approve karta hai.
4. Task complete → summary + step ledger history mein save.

**Pass criteria:** goal bina selector likhe complete; submit bina approval na ho; password snapshot mein na dikhe.

#### J2 — Android same goal (P0)

1. Operator phone app mein browser kholta hai, wahi goal deta hai.
2. Agent WebView mein wahi steps karta hai; approval bottom-sheet se milta hai.
3. App background karke wapas aane par bhi task sahi state mein milta hai.

#### J3 — Vision fallback (P1)

1. Goal us page par jahan button DOM mein nahi milta (canvas/custom).
2. DOM 2 tries fail → screenshot → vision click → verify pass.

#### J4 — Takeover mid-task (P0)

1. Task beech mein user Escape karta hai / Stop dabata hai.
2. Control turant user ke haath; ledger mein `TAKEN_OVER` record.

#### J5 — Tenant isolation (P0)

1. Tenant A ka user Tenant B ki session ID guess karke access try karta hai.
2. Har request 404/403 — koi data leak nahi. (Automated test Phase 4 mein.)

---

### 11. Metrics & Success Criteria

| Metric | MVP Target |
|---|---|
| Task success rate (J1-type flows) | ≥80% bina takeover |
| Approval compliance | 100% sensitive actions approval ke bina nahi |
| Password leakage incidents | 0 (snapshot audit) |
| Median steps per simple form task | ≤10 |
| Vision fallback success (jab DOM fail) | ≥60% |
| Cross-tenant isolation test | 100% pass |
| P95 observe→act latency | ≤2s (DOM), ≤4s (vision) |

---

### 12. Risks & Mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| Sites agent traffic block karein (CAPTCHA, bot detection) | Tasks fail | Real browser path (extension/CDP real events), residential-style egress sirf server-side flows mein, block par graceful takeover |
| Selector rot / site redesign | DOM actions fail | Stable refs + re-verify + vision fallback; koi arbitrary selector LLM ko nahi |
| MV3 service worker death (30s idle) | Session state loss | State `chrome.storage.session` persist + rehydrate; debugger session preserve on reconnect |
| Prompt injection (page mein chhupe instructions) | Galat actions | Page content ko data samjho, instruction nahi; tool gating + domain allowlist + approval gates |
| LLM hallucinates galat element | Galat click/type | Ref-only actions, verify step, bounded retry, maxSteps cap |
| LLM/provider cost zyada | Margin khatm | Usage metering from day 1, snapshot token-optimized (raw HTML nahi), plan limits |
| Play Store policy (AccessibilityService) | App reject risk | MVP mein AccessibilityService nahi — own WebView + CDP path |
| AGPL frameworks (Skyvern) embed karna | Licence risk | Pattern reuse, code copy nahi; licences conscious decision |
| Retail sites agent ko legal/policy se block karein | Kuch flows unavailable | Domain policy + user takeover; product value sirf shopping par dependent nahi |

---

### 13. Release Plan Summary

| Phase | Deliverable | Gate |
|---|---|---|
| 0 | Backend skeleton (Rust: models, gateway, protocol) | `cargo fmt/clippy/test` + `spec check` green |
| 1 | Extension MVP end-to-end (J1) | Real site manual pass |
| 2 | Android MVP end-to-end (J2) | Real device manual pass |
| 3 | Vision fallback (J3) | Canvas test site pass |
| 4 | SaaS hardening (J5 + usage + dashboard UI) | E2E + isolation tests green |

---

### 14. Decisions (LOCKED 10 Dec 2026 — pehle "Open Decisions" thi)

1. **LLM provider — DECIDED: NVIDIA NIM (OpenAI-compatible) + customizable config.** Ek hi OpenAI-compatible adapter banega (`POST /v1/chat/completions`); base URL + API key (`nvapi-...`, owner dega) + model `.env` se aayenge — code mein kabhi hardcode nahi. NIM ka hosted endpoint `https://integrate.api.nvidia.com/v1` hai (verify kiya — docs.api.nvidia.com/nim). **Continue (VS Code extension) jaisa customizable config:** user/admin `.env`/config se provider, base URL, model (DOM ke liye ek, vision ke liye dusra alag), `temperature`, `max_tokens`, timeout, retry — bina code change badal sakte hain. Baad mein koi bhi vision-capable OpenAI-compatible provider (OpenRouter/Groq/NIM/self-hosted) swap hoga. Vision model mandatory hai (screenshot understanding).
2. **Scope — DECIDED: fully universal.** Koi ek fixed flow nahi — koi bhi site, koi bhi goal (form fill, booking, scraping, research sab). Pehla verification **apni demo site** par hoga (form-fill demo page + canvas test page) — koi third-party site dependency nahi.
3. **Product name — DEFAULT LOCKED:** working title `browser-agent-saas` chalega; final brand name baad mein (Phase 4 se pehle socha jayega).
4. **Pricing packaging — DEFERRED to Phase 4 gate:** abhi decide nahi; SaaS hardening se pehle numbers final honge. (Reference sirf: Muse reported Free/$20/$100.)
5. **Beta tenants — DEFAULT LOCKED:** shuru mein sirf owner ka apna workspace; external beta tenants Phase 4 gate par decide honge.

---

### 15. Glossary

| Term | Meaning |
|---|---|
| Tenant / Workspace | Ek SaaS customer (company/team); saara data idhar scoped hota hai |
| Session | Ek goal par chal raha agent task |
| Step | Session ke andar ek action (click/type/navigate/…) |
| Ref | Ek page element ka stable identifier (super-selector style) |
| Observe | Page ka snapshot lena (DOM tree ya screenshot) |
| Takeover | User ka control wapas lena agent se |
| Approval Gate | Sensitive action se pehle user confirmation |
| CDP | Chrome DevTools Protocol — browser ko low-level control ka protocol |
| MV3 | Manifest V3 — Chrome extension ka current platform |



---

# Part 3: Architecture

## Browser Agent — Standalone SaaS Architecture (Extension + Android)

> Product: Ek Muse-style personal/browser agent SaaS feature, standalone project.
> **Backend stack: RUST (decided 10 Dec 2026)** — axum + sqlx + tokio. Spec-first flow (rust-anything): cases pehle, code baad mein.
> Client 1: Browser Extension (MV3) — user's real logged-in browser drive karta hai.
> Client 2: Android Native App (Kotlin) — AI-controlled in-app browser.
> Brain: Isi repo ka backend (`backend/`) — dono clients ke liye ek hi agent loop.

### 1. Core Principle — Hybrid Control (DOM/CDP + Vision)

Har step par pehle DOM/CDP try hoga, fail hone par Vision fallback:

1. **DOM Path (default, fast, reliable)**
   - Page ka cleaned DOM snapshot + interactive elements list backend ko bhejna
   - Har element ko stable `ref` id dena (aria-ref style)
   - LLM `ref` select karke action deta hai: click / type / select / scroll / navigate
   - Client exact element par action karta hai, phir verify snapshot wapas bhejta hai

2. **Vision Path (fallback, jab DOM fail ho)**
   - Canvas/WebGL, shadow DOM, iframe, ya "button dikh raha hai par DOM mein nahi mil raha"
   - Screenshot backend ko HTTP upload hota hai → local disk par save; C1 (Akshar) local chalta hai, sirf C2 par image LLM ko jaati hai (§10–11)
   - LLM coordinates deta hai, client wahan tap/click karta hai
   - Extension: `chrome.tabs.captureVisibleTab`; Android: WebView bitmap capture

3. **Decision rule:** DOM confidence high -> DOM action. Element 2 tries mein nahi mila -> screenshot lo, vision try karo, phir bhi fail -> user ko `takeover` do.

### 2. Agent Loop (dono clients ke liye same)

```
Goal (user)
  -> Observe: DOM snapshot (+ screenshot if needed)
  -> Plan: LLM next action(s) decide karta hai
  -> Approval Gate: sensitive action (payment, delete, send, submit) par user approval
  -> Act: client click/type/navigate karta hai
  -> Verify: naya snapshot, success/failure check
  -> Repeat ... -> Done / user takeover / max-steps stop
```

Background mode: task app band hone ke baad bhi chal sakta hai.
Extension ke liye tab open rehna chahiye; Android ke liye foreground service + notification.

#### REA lessons integrated (Part 7 evidence se)

Muse extension v2.1.75 ke REA teardown (Part 7) ne hamare design ko 4 jagah pakka kiya — ye architecture mein ab lock hain:

1. **Extension policy/serialization core Rust→WASM ho sakta hai** — Muse ka `hatch_browser_core_wasm` (6.5 MB, 25,080 functions, 102 exports) tab admission, 3 policy systems (header/blocked/navigation), aur protocol codec rakhta hai; JS sirf transport hai. Hamare liye: agar extension side ka ref/snapshot logic heavy hua, to wahi pattern — shared Rust crates backend ke saath (types ek jagah). Phase 1 mein decide hoga ki kitna WASM mein jayega; default TS hi rahega.
2. **Live preview = screencast, history = local disk** — Muse `Page.startScreencast` (jpeg frames) se live dikhata hai. Hamare liye dono paths: live preview ke liye screencast (ya periodic screenshot), permanent history ke liye local disk (`LOCAL_STORAGE_DIR`). Screencast frames zstd-compressed (Muse ke paas zstd WASM hai — REA complete, Part 7.8).
3. **Policy revision/epoch optimistic locking** — Muse har policy update mein `expected_policy_revision` / `expected_control_epoch` check karta hai. Hamare domain policy + approval grants mein bhi: har update revision ke saath, stale write impossible (`UPDATE ... WHERE revision = $expected`).
4. **Per-command budgets** — Muse ke `hostcommandrequest_withBudget` jaise: har command ke saath resource budget (timeout + payload cap) — hamare `maxSteps` (FR-S3) ka extension: per-step timeout, snapshot size cap, screenshot limits design mein lock.

Detail evidence: Part 7.1–7.9.

### 3. Backend — RUST (axum + sqlx + tokio + SQLite) — Personal Mode v1

> **DECIDED 10 Dec 2026: Backend Rust mein banega.** Ye koi TS port nahi hai — naya Rust backend spec-first flow se banega (rust-anything skill): pehle `spec/SPEC.md` + cases, owner approve karega, phir `spec check` green hone par hi app "done" hoga. (Muse ka browser-broker bhi Rust binary tha — proven pattern.)

Stack (standalone, is repo ke andar):
- **axum** — HTTP + WebSocket gateway (tokio runtime par)
- **tokio** — async runtime, background tasks, har session loop ek independent task
- **sqlx** — SQLite (v1), compile-time checked queries; migrations via sqlx-cli. `[SaaS-later]`: PostgreSQL
- **serde** — JSON protocol (client ↔ server contract)
- **Auth (v1)** — ek static `LOCAL_API_TOKEN` (constant-time compare), `127.0.0.1` bind. `[SaaS-later]`: `jsonwebtoken` JWT + refresh
- **reqwest** — LLM provider calls (NIM / Inferway)
- **tracing** — structured logs/metrics (step latency, tokens)

#### Module layout (Rust)

```
backend/
  Cargo.toml                 workspace: bin `browser-agent` + lib crates
  spec/                      rust-anything SPEC.md + cases/ + RULES.md
  src/
    main.rs                  axum server bootstrap (failing cases until app written)
    ai/                      LLM client trait + prompt builders (DOM snapshot / vision)
    auth/                    static local token check  [SaaS-later: JWT, tenant resolver]
    browser_agent/           sessions, steps, approvals, ws gateway, usage metering
    storage/                 local file store (screenshots/DOM snapshots) — `LOCAL_STORAGE_DIR/{session}/{step}`
    common/                  errors (thiserror), DTO validation
```

#### DB models (sqlx — compile-time checked)

```sql
-- v1 (SQLite): single user, no tenants. [SaaS-later]: add tenants table + tenant_id on sessions.
CREATE TABLE browser_sessions (
  id          TEXT PRIMARY KEY,          -- uuid
  client      TEXT NOT NULL,             -- EXTENSION | ANDROID
  goal        TEXT NOT NULL,
  status      TEXT NOT NULL DEFAULT 'RUNNING',
  site_host   TEXT,
  steps_used  INTEGER NOT NULL DEFAULT 0,
  max_steps   INTEGER NOT NULL DEFAULT 30,
  tokens_used INTEGER NOT NULL DEFAULT 0,
  created_at  TEXT NOT NULL DEFAULT (datetime('now')),
  updated_at  TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX idx_sessions_created ON browser_sessions(created_at DESC);

CREATE TABLE browser_steps (
  id          TEXT PRIMARY KEY,
  session_id  TEXT NOT NULL REFERENCES browser_sessions(id) ON DELETE CASCADE,
  seq         INTEGER NOT NULL,
  action      TEXT NOT NULL,             -- CLICK | TYPE | NAVIGATE | SCROLL | VISION_CLICK
  target_ref  TEXT,
  provider    TEXT,                      -- router: which provider/model/key label served this step
  model       TEXT,
  tokens      INTEGER,
  approval    TEXT NOT NULL DEFAULT 'NOT_REQUIRED',
  result      TEXT,
  screenshot  TEXT,                      -- relative path under LOCAL_STORAGE_DIR
  created_at  TEXT NOT NULL DEFAULT (datetime('now')),
  UNIQUE (session_id, seq)
);
```

#### Spec-first flow (rust-anything)

1. `rust-anything new backend/` — spec/ scaffold (SPEC.md, RULES.md, cases/)
2. SPEC.md mein: kya input (WS messages, env), kya output (actions, DB rows), bad input par kya, out of scope
3. Cases likhenge (ek run = ek case): e.g. session-create, approval-hold, max-steps-stop, tenant-isolation
4. **Owner `rust-anything spec approve` karega** — bina approval app kabhi "done" nahi
5. `spec check` — fmt + clippy (warnings=errors) + cargo test + cases pass = done
6. Har feature = naya spec round (cases pehle, code baad mein)

#### Concurrency (Rust mein)

- Har session loop independent tokio task; DB writes sqlx transactions mein (SQLite WAL mode)
- Step budget atomic: `UPDATE browser_sessions SET steps_used = steps_used + 1 WHERE id=? AND steps_used < max_steps RETURNING steps_used` — limit check DB level par
- Step append unique `(session_id, seq)` constraint se idempotent

### 4. Client 1 — Browser Extension (MV3, TypeScript)

```
extension/
  manifest.json          MV3, permissions: tabs, scripting, debugger, storage, sidePanel
  src/
    background.ts        Service worker — backend WebSocket, session state machine
    content.ts           Injected per page — DOM snapshot extractor, element ref tagging
    sidepanel/           Goal input, live steps, Approve/Deny, Takeover button
    dom-extractor.ts     Clean snapshot: role/name/tag/value/bbox per interactive element
    actor.ts             ref -> click/type/select via DOM events / Input.dispatchMouseEvent
```

Key points:
- `chrome.debugger` (CDP) se real mouse/keyboard events — synthetic JS click se sites block nahi karti
- Password fields kabhi backend/LLM ko nahi jate (Muse pattern) — `type=password` mask/redact
- Domain allowlist per tenant; payment/banking/medical domains default block
- User hamesha takeover kar sakta hai: tab switch / Esc / sidepanel Stop

### 5. Client 2 — Android Native (Kotlin)

```
android/
  app/src/main/java/.../browseragent/
    MainActivity.kt          WebView host, address bar, tabs
    BrowserViewModel.kt       Session state, step streaming
    DomBridge.kt              evaluateJavascript se snapshot + ref tagging (JS injection)
    VisionCapture.kt          WebView draw to bitmap -> screenshot
    AgentEngine.kt            On-device agent loop (Rust agent-core via JNI/UniFFI, ya Kotlin fallback) — backend/WebSocket nahi
    LlmClient.kt              Seedha HTTPS -> NIM / Inferway (OkHttp), key pool + failover
    LocalStore.kt             App-private SQLite + filesDir (step ledger, screenshots)
    ApprovalSheet.kt          Bottom sheet: action preview + Allow/Deny
```

Key points:
- `WebView.setWebContentsDebuggingEnabled(true)` — development mein CDP inspection possible
- DOM actions JS injection se (elementFromPoint / dispatchEvent), vision actions MotionEvent se
- Keep-alive: foreground service jab task background mein chal raha ho
- Login cookies WebView profile mein rehte hain — kabhi kahin upload nahi hote
- **STANDALONE (locked 11 Dec 2026): phone laptop/LAN/backend par depend nahi karta.** Agent loop, router, ledger, screenshots sab phone par; sirf LLM API ke liye internet. Detail §12.

### 6. Shared Protocol (dono clients, ek contract)

```ts
type ClientToServer =
  | { type: 'session.create'; goal: string; client: 'EXTENSION'|'ANDROID'; url?: string }
  | { type: 'observe.dom'; sessionId: string; snapshot: DomSnapshot }
  | { type: 'observe.vision'; sessionId: string; screenshotRef: string /* step id; bytes HTTP upload se pehle save */ }
  | { type: 'step.result'; sessionId: string; stepId: string; ok: boolean; detail?: string }
  | { type: 'approval.reply'; sessionId: string; stepId: string; decision: 'ONCE'|'TASK'|'SITE'|'ALWAYS'|'DENY' }
  | { type: 'takeover'; sessionId: string }

type ServerToClient =
  | { type: 'action.dom'; stepId: string; action: 'CLICK'|'TYPE'|'SELECT'|'SCROLL'; ref: string; text?: string }
  | { type: 'action.vision_click'; stepId: string; x: number; y: number }
  | { type: 'action.navigate'; stepId: string; url: string }
  | { type: 'session.done'; summary: string }
```

### 7. Security Rules (Personal Mode v1)

**Non-negotiable (agent aur third-party LLM se bachav):**
1. Passwords, OTPs, card numbers kabhi LLM ko nahi jate — client-side redact (`[REDACTED:password]`)
2. Payment/submit/delete/send actions par approval gate; timeout par HOLD, auto-approve kabhi nahi
3. API keys sirf `.env` (laptop) / Android Keystore (phone); kabhi hardcode, commit ya log nahi
4. `maxSteps` + token budget + same-action-3-baar loop guard → takeover
5. Step ledger append-only (debug/replay ke liye)
6. Screenshots/DOM snapshots sirf local disk par; login/payment pages ka screenshot cloud VLM ko nahi (C1 local ya takeover)

**Light-weight (personal device ke liye kaafi):**
7. Laptop daemon `127.0.0.1` par bind; extension ↔ daemon ek static `LOCAL_API_TOKEN`
8. Chhoti sensitive-domain blocklist (banking/medical), user khud edit kare

`[SaaS-later]` (v1 mein nahi): tenant filter har query par, JWT/WebSocket ownership re-check, signed tokens/tenant-prefix paths, admin unblock, RBAC.

### 8. Build Phases

| Phase | Scope | Verification |
|-------|-------|--------------|
| 0 | Backend (RUST): sqlx models + axum WS gateway + protocol types + spec cases | `cargo fmt/clippy/test` + rust-anything `spec check` green |
| 1 | Extension MVP: sidepanel, DOM snapshot, click/type, ek real site par end-to-end goal | Manual: login page -> form fill -> submit (approval ke saath) |
| 2 | Android MVP: WebView browser, DOM bridge, same goal WebSocket se | Manual: phone par same flow |
| 3 | Vision fallback: screenshot + coordinate click dono clients mein | Canvas/custom button site par test |
| 4 | Hardening: approvals, usage metering, domain allowlist, takeover UX, activity log UI | E2E journey test + tenant isolation test |

### 9. Decisions Locked (10 Dec 2026)

- **LLM provider: NVIDIA NIM, OpenAI-compatible adapter** — base URL `https://integrate.api.nvidia.com/v1`, `POST /v1/chat/completions`; API key owner `.env` se dega, code mein kabhi hardcode nahi. Config Continue jaisa customizable: `.env`/config se provider + base URL + model (DOM aur vision alag alag) + temperature/max_tokens/timeout/retry bina code change. Vision-capable model mandatory.
- **Scope: fully universal** — koi fixed flow/site nahi; pehla verification apni demo sites (form-fill + canvas) par.
- **Name/pricing/beta:** working title `browser-agent-saas`; pricing + external beta Phase 4 gate par; beta shuru mein sirf owner workspace.
- Detail: PRD §14 (locked) · `backend/.env.example` template.

### 10. LLM Auto-Switcher & Key Pool (11 Dec 2026, DRAFT — feasibility review pending)

Ek provider ki jagah **router** jo task, token size aur rate-limit dekh kar provider/model/key chunta hai. Dono providers OpenAI-compatible hain, isliye ek hi adapter + alag base URL.

| Tier | Kab | Default route |
|---|---|---|
| A: Fast | chhota prompt (< `ROUTER_FAST_TOKEN_LIMIT`), simple click/verify | Inferway Qwen (free tier) |
| B: Deep | complex form, ambiguous DOM, replan after failure | NVIDIA NIM Llama 3.3 70B |
| C1: Local vision | DOM fail, element par visible text hai | **Akshar** (local, offline): screenshot → word boxes → label match → bbox center click |
| C2: Cloud vision | C1 fail / icon-only / canvas / chart | NIM Qwen2.5-VL 72B / Inferway vision |

**Failover:** 429/402/5xx par next key, phir next provider; cooldown per key (Retry-After ya exponential backoff). Saari keys cooldown mein ho to step fail na ho: session `paused` + user ko clear error.

**Invariants:**
- Storage 100% local; sirf prompt (cleaned DOM / screenshot) LLM provider ko jaata hai. Provider switch hone par bhi redaction rules same lagenge (passwords/tokens kabhi prompt mein nahi).
- Keys sirf `.env` se, kabhi hardcode ya log nahi.
- Har step ke trace mein `provider`, `model`, `key_id` (hash nahi, label), tokens, latency save hota hai (replay/debug ke liye).
- Router ek trait (`LlmProvider`) ke peeche; Phase 0 mein sirf NIM, switcher Phase 1+ mein.

**Token format (TOON in, JSON out):**
- **Input:** cleaned DOM (uniform rows: `ref, role, name, state`) LLM ko **TOON** mein jaata hai: keys ek baar header mein, har row sirf values. Expected bachat ~30-50% vs JSON (andaza, Phase 0 benchmark se confirm hoga). Prompt mein ek chhota TOON example rahega.
- **Output:** agent ka action **strict JSON** (JSON mode/schema) — chhota payload, parse reliability zyada, sab tiers par same schema. Parse fail → 1 retry → upar wale tier par escalate.
- **Screenshots (Tier C):** TOON ka asar nahi; image tokens alag.
- **Phase 0 benchmark:** ek asli page ka DOM JSON vs TOON — token count + planner accuracy dono par. TOON tabhi default jab accuracy barabar ho. Rust encoder: existing crate verify karo, warna chhota custom encoder (flat uniform rows).

### 11. Akshar — Local Vision Engine (C1) (11 Dec 2026, DRAFT)

**Akshar** = owner ka apna Rust offline document/OCR engine (repo: `sarvasva-dev/akshar`, local path `~/projects/minor project/mirage ai`). Single binary (~9.85 MB), axum HTTP server, on-device model (Cactus runtime `.cact`) — 0 cloud, 0 per-page fee. Output mein `WordBox { text, bbox:[x0,y0,x1,y1] }` milta hai.

**Kaam:** "Submit button kahan hai?" → screenshot par OCR → text match → bbox center `(x,y)` → `vision_click`. LLM call zero, screenshot machine se bahar nahi jaata. **Limit:** icon-only buttons, charts, maps, "ye kya dikh raha hai" — ye C2 (cloud VLM) ka kaam.

**Architecture (standalone — dono clients alag, koi LAN nahi):**
```
LAPTOP                                          PHONE (standalone)
Extension ──screenshot──► Rust backend/daemon   Android app (WebView)
                           │ localhost            │ on-device agent-core
                           ▼                      ▼
                        Akshar (/ocr)         C1: on-device OCR (§12)
                           │ C1 miss              │ C1 miss
                           ▼                      ▼
                     C2 cloud VLM (NIM/Inferway)  C2 cloud VLM (direct HTTPS)
```
- **Laptop:** Akshar backend/daemon ke saath `localhost` par; extension screenshot daemon ko bhejta hai.
- **Phone:** laptop se koi connection nahi. Akshar laptop par hi rehta hai; phone par C1 alag engine (§12).
- Config (laptop) `.env`: `AKSHAR_URL`, `AKSHAR_LIB_PATH`, `AKSHAR_MODEL_PATH`, `VISION_C1_MIN_CONFIDENCE`.
**Decision rule:** DOM 2 tries fail → C1 (Akshar) 1 try → verify → fail ho to C2 → fail ho to takeover. Coordinates hamesha client ke viewport/device-pixel-ratio mein convert hote hain (screenshot scale ke hisaab se).
- Same text multiple jagah ho (e.g. 2 "Submit") → ambiguous: C2 ya user se poochho, guess mat karo.
- Sensitive pages (login/payment) par bhi C1 pehle — yahi privacy ke liye best hai, cloud tak jaana hi na pade. Rule dono platforms par same.

**Open risks / pehle verify karo:**
- ✅ **Verified (11 Dec 2026, dev laptop):** engine `libcactus.so` (1.9 MB) + model `ocr_v1.cact` (21 MB) present; CLI binary `dist/akshar-linux-x86_64` chalta hai, `--json` mein `lines[].bbox` + `confidence` deta hai. Chhota model → RAM concern nahi.
- ✅ **UI-screenshot test (synthetic login page, 6 labels, light/dark/small font):**
  - `--mode ocr/auto` (~230-270 ms): plain text labels 4/4 sahi, bbox accurate (click point label ke andar), **par filled/outlined buttons 0/2 miss** (garbage text, e.g. "EE [80"); small font mein button lines gayab.
  - `--mode tiled` / `vision` (~1.0-1.4 s): light + dark mein **6/6 labels, buttons bhi**.
  - **Rule:** C1 hamesha `tiled` mode se (buttons chahiye); fast `ocr` mode sirf plain-text label ke liye. Latency budget ~1.2 s — vision ≤4s target mein fit.
- ⚠️ **Abhi nahi naapa:** real sites ke screenshots, chhota font + tiled, icon-only buttons, Hindi UI, HiDPI scaling. Test synthetic tha (ek font, 900x520) — Phase 3 eval set mein asli screenshots se confirm karo.
- Phone par Akshar ka port **unverified** (uske setup mein sirf Linux/macOS runtime wheels hain) — §12 mein alternatives. Latency target ≤4s vision step dono par apply.
- Akshar repo mein 10 uncommitted changes hain — pin ek commit/tag jo hum use karte hain.

### 12. Android Standalone (LOCKED 11 Dec 2026)

Owner requirement: **phone par standalone — laptop/Wi-Fi/LAN wala setup nahi.** Phone ko sirf internet chahiye, wo bhi sirf LLM API ke liye.

**Phone par kya chalta hai (sab on-device):**
| Layer | Kaise |
|---|---|
| WebView + DomBridge + overlay/approval UI | Kotlin |
| Agent loop (observe → plan → act → verify, retry budget, maxSteps) | `agent-core` (neeche) |
| LLM router + key pool + TOON encoder | `agent-core`; HTTPS seedha NIM / Inferway |
| Step ledger + screenshots | App-private SQLite + `filesDir` — phone ke bahar kuch nahi jaata |
| API keys | User app ke Settings mein daalta hai → Android Keystore-backed encrypted storage (`.env` phone par nahi hota) |
| Background | Foreground service (task chalte waqt) |

**`agent-core` — shared Rust library crate (Phase 0 ka design rule):** agent loop, `LlmProvider` router, TOON encoder, ledger trait ek **lib crate** mein; laptop par uske upar patla axum daemon, phone par patla JNI/UniFFI shell (`cargo-ndk`, arm64-v8a). Isse logic ek hi baar likha jaata hai.
- **Fallback (agar Rust-on-Android build bhaari lage):** Kotlin mein same loop reimplement (OkHttp + Room). Decision Phase 2 shuru par; Phase 0 mein bas itna ki core lib crate rahe, binary nahi — dono raaste khule rahenge.

**Phone par C1 vision (Akshar ke bina):** Akshar ka Android runtime verified nahi, isliye Phase 3 mein ek spike:
1. On-device OCR (jaise ML Kit text recognition, bundled/offline — Devanagari support verify karna) → word boxes → same "label match → bbox center" rule.
2. Ya Akshar/Cactus ka Android (arm64) build, agar runtime milta hai.
3. Dono fail → phone par sirf C2 (cloud VLM); privacy rule: login/payment pages par screenshot cloud na jaye (DOM-only ya takeover).
Jo bhi chune, UI screenshots par eval set (Phase 3) se measure karke.

**Constraints jo accept hain:** phone par RAM/battery limited → 3B+ local LLM nahi, LLM hamesha cloud API; offline mein agent kaam nahi karega (sirf browse); low-end phone par tiled-style OCR slow ho sakta hai — latency measure karna.

**Security (personal mode):** phone ka sandbox hi boundary hai — koi JWT/tenant/signed-token nahi. Rakhna: password-field redaction, approval gate (payment/submit/delete), key Keystore mein, maxSteps/token budget.

**Open risks:** Inferway model IDs/free-tier limits unverified; free-tier par screenshots/DOM bhejna privacy-wise sochna hai; tiers ke beech JSON-output quality alag ho sakti hai (schema + retry + escalate se handle).



---

# Part 4: Research

## Research Notes — Browser Automation (Extension + Android, DOM+Vision)

> Sources: Chrome for Developers docs, surfs.dev MV3/CDP guide, browser-use engineering blog,
> agentscamp/aiworkflowlab framework comparisons, mituakter Android study, Meta Muse help/docs,
> mouse.dev Muse browser teardown. Date: 2026-12-10.

### 1. Extension: do control paths hain, dono chahiye

| Path | Kaise | Strength | Weakness |
|------|-------|----------|----------|
| Content script (`chrome.scripting`) | Page mein JS inject karke DOM padhna/click | No warning banner, page-local data extraction ke liye ideal, debugger attachment lifetime chhoti | Shadow DOM access nahi, synthetic events detectable, CSP restrictions, file upload/network control nahi |
| CDP (`chrome.debugger`) | Low-level DevTools protocol: Input.dispatchMouseEvent, DOM, Runtime, Network | Real mouse/keyboard events (sites bot nahi samajhti), cross-origin iframe support, screenshot, network interception | Har attach par Chrome warning banner (Cancel dabane se session khatm), ek tab par ek hi debugger |

**Surfs.dev ka proven pattern (MV3 agent):**
- Service worker = conductor (routing, tool-gating, session memory)
- Offscreen document (`chrome.offscreen`) = heavy kaam (DOM parsing, canvas, local inference) kyunki service worker mein DOM nahi hota
- CDP bridge gated rakho — content script se jo ho sakta hai wo wahi karo, CDP sirf jab real events chahiye
- Tool gating: har tool schema-validated, domain allowlist, human approval checkpoint — model ko arbitrary selector/URL banane mat do
- UA/Client Hints harmony: UA override karo to `Emulation.setUserAgentOverride` se matching metadata — warna inconsistency bot-detection trigger karti hai

**Anti-patterns (avoid):**
- Model ko arbitrary CSS/XPath selectors synthesize karne dena → stable attributes (data-* ids) prefer karo, re-verify karo
- Infinite element-wait loops → backoff + max-attempt window
- UA globally override karna → sirf attached target tak rakho

### 2. MV3 service worker traps (production mein mile hain)

- **30s idle par worker terminate** ho jata hai. Chrome 118+ se active `chrome.debugger` session worker ko zinda rakhta hai, aur Chrome 116+ se WebSocket traffic idle timer reset karta hai — lekin brief inactivity par worker phir bhi mar sakta hai.
- **Global variables = state loss.** Minimal state (`tabId`, `sessionId`, targetId) `chrome.storage.session` mein persist karo, worker restart par rehydrate + `chrome.tabs.get()` se validate karo.
- **WebSocket drop par debugger detach MAT karo** — relay disconnect par debugger attached rakho, reconnect karke existing sessions re-announce karo. (Ek real bug: relay hiccup par saare debugger sessions udd jate the.)
- fetch/event par 5 min max processing, 30s fetch timeout — lambے kaam offscreen ya backend par rakho.

### 3. CDP-first kyun (browser-use ka Playwright → CDP migration)

- Playwright ek extra Node.js websocket hop add karta hai — hazaaron CDP calls (element position, opacity, paint order, aria) par latency jama hoti hai
- Raw CDP: element extraction, screenshots, actions sab massively faster
- **Super-selector pattern (hamare `ref` system ka blueprint):** har node = `{targetId, frameId, backendNodeId, framePath, x/y, elementIndex}` — zero guessing ki input kis frame ko jaye, DOM churn ke baad bhi re-find
- Event-driven re-observe: sirf actions ke baad nahi, page khud badle to bhi state fresh — watchers `Target.*`/`Page.*` events sunte hain
- Cross-origin iframe (OOPIF) support Playwright abstraction se mushkil tha, CDP se natural hai

### 4. Framework landscape — pattern reuse kar sakte hain (MIT/Apache, clean reimplementation)

| Framework | Approach | License | Hamare liye lesson |
|-----------|----------|---------|--------------------|
| browser-use | Autonomous loop, pruned interactive tree with refs → JSON decision → re-observe → done | MIT | Agent loop settled pattern: ≤5 actions per step, page-changing action last, fail-fast. Grounding = `DOMSnapshot.captureSnapshot` + `Accessibility.getFullAXTree` merge |
| Stagehand (v4) | Code-first SDK: `act()/extract()/observe()` primitives, CDP under the hood (no Playwright), schema-validated extraction | MIT | Deterministic code pehle, AI sirf jahan selectors rot hon. TS/Python/Go SDKs |
| Skyvern | Vision-first RPA replacement, CAPTCHA + 2FA (TOTP/email/SMS) handling, visual workflow builder | AGPL-3.0 (product mein embed karna hai to conscious decision) | Vision-first volatile enterprise portals par jeet-ta hai; 2FA/login flows "unglamorous essentials" hain |

Hybrid (DOM+Vision) hamara design inse teeno ke lessons combine karta hai: DOM refs primary (browser-use/Stagehand), vision fallback + 2FA handling (Skyvern).

### 5. Android: surface comparison (research ka nishkarsh)

| Surface | Verdict |
|---------|---------|
| **CDP on own WebView** | ✅ Best — `setWebContentsDebuggingEnabled(true)` se `webview_devtools_remote_<pid>` unix socket milta hai, `adb forward` karke Puppeteer/Playwright `connectOverCDP` se drive hota hai (Android 16 par verified). Full CDP surface: DOM, Runtime, Network, Input.dispatchTouchEvent, screenshots, screencast. Production app mein CDP endpoint ko apne native code se on-device hi consume karna hai (adb sirf dev ke liye) |
| AccessibilityService | Play Store declaration risk, fragile, semantics collapse ho jata hai hybrid login pages par |
| Appium/UiAutomator/Maestro | adb chahiye — production app mein possible nahi |
| Cross-app Chrome CDP | SELinux blocks karta hai |
| Custom Tabs | DOM access nahi milta |
| GeckoView | CDP nahi (Marionette/BiDi only) |

**Android field study (mituakter, Nov 2025) — hybrid ka sabse bada proof:**
Deterministic accessibility-tree runner vs screenshot VLM runner test kiya gaya. WebView hybrid login pages par **tree collapse ho gaya** (ek generic container + unlabeled nodes — email field ka naam hi nahi milta), tree runner fail. VLM (vision) field ko dekh kar tap kar gaya. Lekin vision ki weakness: kaunsa DOM element hit hua guarantee nahi. **Failure modes complementary hain → hybrid (DOM primary + vision fallback) sahi design hai.**

**Agentic WebView (awv.shantoislam.dev) — ready concepts:**
- Semantic DOM extraction → token-optimized a11y tree (raw HTML se >90% kam tokens)
- Stable `ElementRef`: documentId + frameId + elementId + revision — DOM mutation par stale click nahi
- Verified execution: visibility, pointer occlusion, resulting page change check karke success receipt
- Hardware-level touch: real `MotionEvent` synthesize (JS dispatch se gesture-sensitive webapps par ye chahiye)
- Sensitive data auto-redact, HTTPS-only, domain allow/deny policies

**Lesson for hamara Android design:** `DomBridge` (JS injection se AX-tree + refs) primary, vision fallback, aur har action ke baad verify step — bilkul Architecture (Part 3) wala loop.

### 6. Muse se lessons (pricing/security, jo hamare SaaS mein apply honge)

- **Pricing reported (unofficial, no official pricing page):** Free (100M tokens/week) / Power $20/mo (500M/week) / Maximum $100/mo (3B/week). Usage meter free tier mein bhi dikhta hai, limit se pehle warning.
- **Security model jo copy karna hai:**
  - Har user ka isolated VM; credentials Secure Credentials Store mein, model password dekhta hi nahi, use se pehle checks (sahi service hai? user ne authorize kiya tha?)
  - Advertisements se isolation: conversations/ads data mix nahi hota
  - Transparency: avatar par live status, Activity Log, scheduled tasks view, task details approval se pehle
- **Limitations jo hamare liye opportunities hain:**
  - Retailers (Amazon, Target, Adidas) agent ko block karte hain — residential egress + real-browser path (extension) isi ka answer hai
  - Reliability gaps (band restaurants recommend kiye, message draft kiya par bheja nahi) — verification step + fail-fast hamare loop mein already hai
  - Enterprise needs (audit, data residency) consumer product mein nahi — hamare SaaS mein tenant isolation + append-only step ledger ye gap bharta hai

### 7. Final design confirmations (research ke baad)

1. **Extension:** content-script DOM extraction primary + CDP real-events jab zaroorat; service worker conductor, offscreen doc DOM-heavy kaam ke liye; state `chrome.storage.session` mein persist.
2. **Android:** own-WebView + CDP/DOM-bridge; JS injection se snapshot, MotionEvent se touch; AccessibilityService avoid (Play policy risk).
3. **Element refs:** super-selector style `{target/frame/backendNodeId, bbox, stableOrdinal}` — DOM churn resistant.
4. **Loop:** browser-use pattern — pruned tree → ≤5 actions → re-observe → done; vision fallback Skyvern-style jab DOM semantics na hon.
5. **Tool gating:** schema-validated tools, domain allowlist, approval checkpoints — model kabhi arbitrary selector/URL invent nahi karta.



---

# Part 5: DFD

## DFD — Browser Agent SaaS (Data Flow Diagrams)

| Field | Value |
|---|---|
| Product | Browser Agent SaaS |
| Version | 0.1 (Draft) |
| Date | 10 Dec 2026 |
| Related docs | `PRD (Part 2)` · `Architecture (Part 3)` · `Research (Part 4)` · `Wireframe Spec (Part 6)` |

DFD notation: **[External Entity]** → (Process) → ══ Data Store ══, teer (arrow) par data ka naam.
Teen levels hain: **Level 0 (Context)** → **Level 1 (System decomposition)** → **Level 2 (Agent loop detail)**.

---

### Level 0 — Context Diagram

System ek hi box hai. Bahar ke actors: user (extension/Android dono se), target websites,
LLM provider(s) (NIM / Inferway), aur local disk storage (system ke andar, external actor nahi).

```mermaid
flowchart LR
    subgraph EXT["External Entities / Actors"]
        U["👤 User<br/>(Operator / Admin / Viewer)"]
        WEB["🌐 Target Websites<br/>(form, portal, booking, shop)"]
        LLM["🧠 LLM Provider<br/>(NVIDIA NIM / Inferway — OpenAI-compatible)"]
    end

    SYS["⚙️ Browser Agent SaaS System<br/>(backend + extension + android app)"]

    U -- "goal, approvals, takeover/stop" --> SYS
    SYS -- "live steps, approval requests, summaries" --> U
    SYS -- "DOM actions: navigate / click / type<br/>(via client devices)" --> WEB
    WEB -- "page DOM, screenshots, responses" --> SYS
    SYS -- "snapshot + prompt (redacted)" --> LLM
    LLM -- "next action decision (ref / coordinates)" --> SYS
```

#### Level 0 mein data flows ki list

| # | From → To | Data |
|---|---|---|
| F0.1 | User → System | Goal text, approval replies, takeover/stop commands, settings |
| F0.2 | System → User | Live step status, approval requests, task summaries, history |
| F0.3 | System → Websites | Navigation, clicks, typed text (client device ke through) |
| F0.4 | Websites → System | Page DOM snapshot, screenshots, page state changes |
| F0.5 | System → LLM | Redacted DOM snapshot / screenshot + goal + tool schema |
| F0.6 | LLM → System | Next action (ref-based ya vision coordinates), step summary |
| F0.7 | System ↔ Local Disk | Screenshot/DOM snapshot write aur read (system ke andar, `LOCAL_STORAGE_DIR`) — external flow nahi |

---

### Level 1 — System Decomposition

Backend ke andar modules aur data stores; dono clients WebSocket gateway se judte hain.

```mermaid
flowchart TB
    subgraph CLIENTS["Clients (Device Par)"]
        EXT["🧩 Browser Extension (MV3)<br/>sidepanel · content script · CDP bridge"]
        AND["📱 Android App (Kotlin)<br/>WebView · DomBridge · VisionCapture"]
    end

    subgraph BACKEND["Backend — RUST axum (browser_agent module)"]
        GW["🔌 BrowserGateway<br/>(axum WebSocket / tokio)"]
        AUTH["🔐 Auth + Tenant Resolver<br/>(JWT, tenantId, roles)"]
        LOOP["♾️ AgentLoopService<br/>Observe → Plan → Act → Verify"]
        APR["✅ ApprovalService<br/>policy + permission grants"]
        SESS["📋 SessionService<br/>lifecycle + step ledger"]
        USE["📊 UsageMeterService<br/>steps/tokens, plan limits"]
        AI["🧠 AiClient<br/>prompt builders (DOM / Vision)"]
        STO["🗄️ StorageService<br/>local file store"]
    end

    LLM["🧠 LLM Provider (External)"]
    WEB["🌐 Target Websites (External)"]

    D1[("D1 Tenant + User")]
    D2[("D2 BrowserSession")]
    D3[("D3 BrowserStep Ledger")]
    D4[("D4 Domain Policy +<br/>Approval Grants")]
    D5[("D5 Usage Meter")]
    D6[("D6 Screenshots (local disk files)")]

    EXT -- "WSS: session.create, observe.dom/vision,<br/>step.result, approval.reply, takeover" --> GW
    AND -- "WSS: same protocol" --> GW
    GW -- "live steps, approvals, done" --> EXT
    GW -- "live steps, approvals, done" --> AND

    GW --> AUTH
    AUTH <--> D1
    GW --> SESS
    LOOP --> SESS
    SESS <--> D2
    SESS <--> D3
    LOOP --> APR
    APR <--> D4
    LOOP --> USE
    USE <--> D5
    LOOP --> AI
    AI -- "redacted snapshot + goal" --> LLM
    LLM -- "action decision" --> LOOP
    LOOP -- "action.dom / action.vision_click / navigate" --> GW
    GW -- "commands" --> EXT
    GW -- "commands" --> AND
    EXT -- "page actions on" --> WEB
    AND -- "page actions on" --> WEB
    STO --> D6
    LOOP -- "screenshotRef (step id)" --> STO
```

#### Level 1 processes ki responsibility

| Process | Kaam | Input | Output |
|---|---|---|---|
| BrowserGateway | Extension/Android dono se WebSocket connection, protocol routing | Client messages | Commands client ko, events loop ko |
| Auth + Tenant Resolver | JWT verify, `tenantId` + role resolve | Token/header | Authenticated context har request mein |
| AgentLoopService | Observe→Plan→Act→Verify orchestration, retry, maxSteps | Snapshot, LLM decision | Next action ya session end |
| ApprovalService | Sensitive action detect, approval request, grant store (once/task/site/always) | Proposed action | Approved/Denied decision |
| SessionService | Session create/status/step ledger append | Events har step se | Persistent audit trail (D2/D3) |
| UsageMeterService | Steps/tokens atomic increment, plan limit check | Har step | Usage rows (D5), limit warnings |
| AiClient | Prompt banana (DOM tree ya vision), schema-validated response parse | Snapshot + goal + history | Structured action decision |
| StorageService | Local disk write/read, tenant-prefix paths, signed-token serve | Screenshot bytes / step id | File path + short-lived serve token |

---

### Level 2 — Agent Loop Detail (Ek Step Ka Flow)

Ye sabse important diagram hai — ek goal se task complete hone tak har step mein data kahan se kahan jata hai.

```mermaid
flowchart TD
    START(["User goal deta hai<br/>(Extension sidepanel / Android)"]) --> P1
    P1["1. Session Create<br/>tenantId + userId + goal + client type"] --> D2W[("D2 BrowserSession<br/>status=RUNNING")]
    D2W --> P2

    subgraph OBS["OBSERVE — Client Page Dekhta Hai"]
        P2["2. Page Snapshot<br/>DOM interactive elements + refs<br/>(passwords client-side redact)"]
        P2V{"DOM confident_quality?"}
        P2 --> P2V
        P2V -- "ha, elements mile (# try ≤ 2)" --> SNAP["DOM Snapshot"]
        P2V -- "nahi (canvas / shadow DOM /<br/>element nahi mila)" --> P2B["2b. Screenshot Capture<br/>Extension: captureVisibleTab<br/>Android: WebView bitmap"]
        P2B --> UPLOAD["HTTP Upload → Local Disk<br/>(tenant-prefix path)"]
        UPLOAD --> SNAPV["Vision Snapshot<br/>(screenshotRef)"]
    end

    SNAP --> P3
    SNAPV --> P3
    P3["3. Plan — LLM Decision<br/>AiClient: goal + snapshot + schema<br/>→ CLICK/TYPE/NAVIGATE (ref)<br/>ya VISION_CLICK (x,y)"] --> P4

    P4{"4. Sensitive action hai?<br/>(payment / submit / send / delete)"}
    P4 -- "ha" --> P4A["4a. Approval Request<br/>Preview: kya hoga, kis site par"]
    P4A --> WAIT{"User decision<br/>(No timeout = HOLD)"}
    WAIT -- "Deny" --> DENY["Step DENIED record<br/>loop: dusra raasta / takeover offer"]
    WAIT -- "Allow (once/task/site/always)" --> GRANT[("D4 Approval Grants")]
    GRANT --> P5
    P4 -- "nahi" --> P5

    P5["5. Act — Client Action Karta Hai<br/>Extension: CDP real events<br/>Android: JS inject / MotionEvent"] --> P6
    P6["6. Verify — Naya Snapshot<br/>expected change hua?<br/>result back to server"] --> P7
    P7{"Success?"}
    P7 -- "ha" --> LEDGER["Step Ledger Append<br/>(seq, action, ref, result, latency)"]
    P7 -- "nahi, retry left hai" --> P2
    P7 -- "nahi, retries khatm" --> TAKE["Takeover Prompt<br/>(status=TAKEN_OVER option)"]
    TAKE --> DONECHK

    LEDGER --> USAGE["Usage Increment<br/>(atomic, D5)"]
    USAGE --> DONECHK{"Task complete<br/>ya maxSteps hit?"}
    DONECHK -- "nahi" --> P2
    DONECHK -- "complete" --> END1(["Session DONE<br/>Summary user ko<br/>Ledger + screenshots history mein"])
    DONECHK -- "maxSteps" --> END2(["Session STOPPED<br/>Reason + summary user ko"])

    DENY --> DONECHK
```

#### Level 2 notes

- **Har bounce server→client→server ek "step" hai** aur D3 ledger mein append-only record hota hai — kabhi update/delete nahi.
- **Screenshot pehle backend ko HTTP upload hota hai** (local disk par save, WebSocket par badi base64 payload nahi); WS par sirf `screenshotRef`. C1 Akshar local file padhta hai; C2 par hi image LLM provider ko jaati hai.
- **Approval HOLD hai:** user jawab na de to action kabhi khud proceed nahi hota (FR-P4).
- **Retry budget:** pehle 2 DOM tries, phir 1 vision try, phir takeover prompt — infinite loop impossible.
- **Redaction client par hoti hai:** password/OTP/card snapshot banne se pehle hi mask ho jate hain; server ko kabhi milte hi nahi.

---

### Level 2b — Approval & Policy Flow

```mermaid
flowchart TD
    A(["Proposed Action<br/>(LOOP se)"]) --> B{"Domain policy check<br/>D4 allow/block list"}
    B -- "blocked domain" --> X1(["Action BLOCKED<br/>ledger mein record, user ko reason"])
    B -- "allowed" --> C{"Sensitive category?"}
    C -- "nahi (click, scroll, type normal field)" --> GO(["Proceed — Act step"])
    C -- "ha (payment/submit/send/delete)" --> D{"Existing grant hai?<br/>task/site/always (D4)"}
    D -- "ha, valid grant" --> GO
    D -- "nahi" --> E["Approval Request bhejो<br/>(client: sidepanel modal / bottom sheet)"]
    E --> F{"User reply"}
    F -- "Allow once" --> GO
    F -- "Allow for task" --> SAVE1[("D4 grant scope=TASK")] --> GO
    F -- "Allow for site" --> SAVE2[("D4 grant scope=SITE")] --> GO
    F -- "Always allow" --> SAVE3[("D4 grant scope=ALWAYS")] --> GO
    F -- "Deny / timeout" --> HOLD(["Action HOLD/DENIED<br/>ledger record, loop dusra raasta<br/>ya takeover offer karega"])
```

> Note: `ALWAYS` grant bhi category-wise hota hai (jaise "is site par submit hamesha allow") — blanket "sab kuch allow" kabhi nahi. Admin domain blocklist grant se upar hoti hai.

---

### Data Stores (Level 1–2 mein use hone wale)

| Store | Naam | Andar kya hai | Access rule |
|---|---|---|---|
| D1 | Tenant + User | Workspaces, users, roles (Admin/Operator/Viewer) | Har query `tenantId` filtered |
| D2 | BrowserSession | Goal, status, client type, siteHost, stepsUsed/maxSteps | Owner tenant hi access kare |
| D3 | BrowserStep Ledger | Append-only steps: seq, action, ref, approval, result, latency | Kabhi update/delete nahi |
| D4 | Domain Policy + Approval Grants | Allow/block domains, once/task/site/always grants | Admin manage kare; grant expiry/scope ke saath |
| D5 | Usage Meter | Per-tenant/user steps & tokens, plan limits | Atomic increment only |
| D6 | Screenshots (local disk) | Step screenshots, `tenantId/sessionId/stepId` prefix path | Authenticated endpoint + signed token ≤15 min; retention policy se purge |

---

### Data Dictionary (Main Flows)

#### Goal Submit (Client → Server)

| Field | Type | Notes |
|---|---|---|
| `goal` | string | User ka natural-language maksad |
| `client` | enum | `EXTENSION` \| `ANDROID` |
| `url?` | string | Optional starting URL |

#### DOM Snapshot (Client → Server)

| Field | Type | Notes |
|---|---|---|
| `sessionId` | string | Chal raha session |
| `url` | string | Current page URL |
| `elements[]` | array | Sirf interactive elements: `{ref, role, name, tag, bbox, value?}` — password value kabhi nahi (redacted) |
| `title` | string | Page title (context ke liye) |

#### Action Command (Server → Client)

| Field | Type | Notes |
|---|---|---|
| `stepId` | string | Ledger seq se link |
| `action` | enum | `CLICK` \| `TYPE` \| `SELECT` \| `SCROLL` \| `NAVIGATE` \| `VISION_CLICK` |
| `ref?` | string | DOM action ke liye element ref |
| `x, y?` | number | Vision click coordinates (screenshot space) |
| `text?` | string | TYPE action ke liye text |

#### Approval Request / Reply

| Field | Type | Notes |
|---|---|---|
| `category` | enum | `PAYMENT` \| `SUBMIT` \| `SEND` \| `DELETE` |
| `preview` | string | "Kya hoga" human-readable summary |
| `decision` | enum | `ONCE` \| `TASK` \| `SITE` \| `ALWAYS` \| `DENY` |

#### Step Result (Client → Server)

| Field | Type | Notes |
|---|---|---|
| `ok` | boolean | Action expected tareeke se hua? |
| `detail?` | string | Error reason agar fail |
| `latencyMs` | number | Observability ke liye |

---

### DFD Rules Followed (Checklist)

- [x] Har process mein kam se kam ek input aur ek output (no black holes)
- [x] Har data store se data sirf process ke through hi guzarta hai
- [x] External entities Level 0 ke bahar hain, Level 1 mein andar ke stores dikhe
- [x] Koi process ek store se dusra store directly nahi padhta (sab AgentLoop/SessionService ke through)
- [x] Har flow par data ka naam likha hai (unnamed arrows nahi)

---

### Ek Line Mein Summary

**User goal deta hai → client page snapshot (redacted) bhejta hai → LLM ref/coordinate decide karta hai → sensitive ho to approval → client act karta hai → verify → ledger mein record → repeat until done/takeover/maxSteps.**



---

# Part 6: Wireframe Spec

## Wireframe — Browser Agent SaaS

| Field | Value |
|---|---|
| Product | Browser Agent SaaS |
| Version | 0.1 (Draft) |
| Date | 10 Dec 2026 |
| Visual version | `Visual Wireframe (Appendix A)` (isi folder mein — browser mein khol kar dekho) |
| Related docs | `PRD (Part 2)` · `DFD (Part 5)` · `Architecture (Part 3)` |

> Ye wireframe low-fidelity layout spec hai: har screen ka purpose, layout (ASCII sketch),
> elements, states aur interactions. Final visual design (colors, typography) iske upar banege.
> Visual look reference ke liye `Visual Wireframe (Appendix A)` dekho — warm light theme, mobile-first.

### Design Rules (sab screens par lagu)

1. **Touch targets ≥48px** (Android), extension sidepanel mein bhi comfortable click areas.
2. **Thumb-zone CTAs** mobile par neeche; destructive actions (Deny/Stop) hamesha visible lekin alag color mein.
3. **Live status har screen par** — agent kya kar raha hai ek line mein saaf dikhe ("Page dekh raha hai…", "Form bhar raha hai…", "Approval chahiye").
4. **Koi dead-end nahi** — har error/empty state mein agla step button hota hai.
5. **Light warm editorial theme** — pitch-black/purple neon nahi; saaf light background, ek accent color, saaf typography.
6. Desktop dashboard container `max-w-7xl`; mobile single-column.

---

### Screen Map

```
Extension:  S1 Onboarding/Connect → S2 Sidepanel Idle → S3 Sidepanel Running
            → S4 Approval Modal → S5 Done/Failed Summary → (loop back S2)
Android:    S6 Browser Home → S7 Running (overlay + steps drawer)
            → S8 Approval Bottom Sheet → S9 Done/Failed → S10 History
Web:        S11 Dashboard Sessions List → S12 Session Detail/Replay
            → S13 Settings (Domains, Approvals, Devices, Usage)
```

---

### S1 — Extension Onboarding / Connect

**Purpose:** Pehli baar extension install karne par account connect karna.

```
┌─────────────────────────────────┐
│  Browser Agent                  │
│  ─────────────────────────────  │
│  (icon)  Apna agent connect     │
│          karein                 │
│                                 │
│  1. Extension install ho gaya ✓ │
│  2. Account se connect karein   │
│                                 │
│  ┌───────────────────────────┐  │
│  │   Connect Account →       │  │  ← primary CTA (48px)
│  └───────────────────────────┘  │
│                                 │
│  Connecting... / Connected ✓    │
│  Workspace: <tenant name>       │
│                                 │
│  Note: Agent sirf un sites par  │
│  chalega jinki aap permission  │
│  dein. Passwords kabhi server  │
│  par nahi jate.                 │
└─────────────────────────────────┘
```

| Element | Behavior |
|---|---|
| Connect button | Backend se device token lega, workspace dikhayega |
| Connected state | "Connected ✓" + workspace name; Disconnect option settings mein |
| Error state | "Connection fail — Dobara try karo" (dead-end nahi) |

---

### S2 — Extension Sidepanel: Idle / New Goal

**Purpose:** Goal likhna aur task start karna.

```
┌─────────────────────────────────┐
│  Browser Agent        ● Live    │
│  ─────────────────────────────  │
│  Kya karwana hai?               │
│  ┌───────────────────────────┐  │
│  │ Example: Is form mein     │  │
│  │ details bhar do...        │  │
│  │                           │  │
│  └───────────────────────────┘  │
│  Site: example.com (current tab)│
│  [Start Task →]                 │  ← primary CTA
│                                 │
│  ── Pichhle tasks ────────────  │
│  • Form fill — example.com ✓    │
│  • Price check — shop.com ✓     │
│  (chhoti history list)          │
└─────────────────────────────────┘
```

| Element | Behavior |
|---|---|
| Goal textarea | Multi-line, placeholder example ke saath |
| Current site chip | Active tab ka host; block domain ho to warning icon + reason |
| Start Task | Session create → Running screen (S3) |
| History list | Last 5 sessions, click par S12 jaisi detail (extension mein compact summary) |

**States:** Empty goal (Start disabled) · Blocked domain (Start disabled + reason) · Running (input disabled).

---

### S3 — Extension Sidepanel: Running

**Purpose:** Live transparency — user dekhe agent kya kar raha hai, kabhi bhi roke/takeover kare.

```
┌─────────────────────────────────┐
│  ← Task chal raha hai    [Stop] │
│  Status: Page dekh raha hai…    │
│  Site: example.com/form         │
│  Step 4 / 30                    │
│  ────────────────────────────── │
│  ✓ 1. Page khola                │
│  ✓ 2. Form mila                 │
│  ✓ 3. Naam bhara                │
│  ● 4. Email bhar raha hai…      │
│  ○ 5. Submit (approval lagega)  │
│                                 │
│  [ 👁 Khud karo (Takeover) ]    │
│  [ ■ Stop Task ]                │
└─────────────────────────────────┘
```

| Element | Behavior |
|---|---|
| Status line | Har step par badalta hai: "Page dekh raha hai…" → "Form bhar raha hai…" → "Approval chahiye" |
| Steps timeline | Completed ✓, current ● (pulsing), upcoming ○; sensitive upcoming step par lock icon |
| Takeover button | Turant control user ko; session `TAKEN_OVER` ledger mein record |
| Stop button | Session gracefully band — agent aage kuch nahi karega |
| Auto-scroll | Naya step aate hi list neeche scroll; user upar scroll kare to follow ruk jata hai |

**States:** Running · Waiting approval (S4 khulta hai) · Failing/retrying662 ("Dobara try kar raha hai…") · Takeover confirm.

---

### S4 — Extension Approval Modal

**Purpose:** Sensitive action se pehle saaf preview + decision. (PRD FR-P1..P4)

```
┌─────────────────────────────────┐
│  ⚠ Approval chahiye             │
│  ─────────────────────────────  │
│  Action: Form submit karna      │
│  Site:   example.com            │
│  Detail: "Register" button      │
│          dabega. Details:       │
│          naam/email bhare hue.  │
│                                 │
│  ┌───────────────────────────┐  │
│  │   ✓ Haan, karo (ek baar)  │  │
│  └───────────────────────────┘  │
│  [ Is task ke liye allow ]      │
│  [ Is site ke liye allow ]      │
│  [ Hamesha allow ]              │
│  [ ✕ Nahi (Deny) ]              │
│                                 │
│  Jawab na mile to action hold   │
│  rahega — khud aage nahi badhega│
└─────────────────────────────────┘
```

| Element | Behavior |
|---|---|
| Action preview | Kya hoga, kis site par, kis element par — human-readable |
| 5 options | Once (primary) / Task / Site / Always / Deny — Muse-style granularity |
| Timeout behavior | Koi auto-approve nahi; hold state + reminder |
| Deny | Agent dusra raasta dhundhega ya takeover offer karega — session rukta nahi, loop rukta hai |

---

### S5 — Extension Done / Failed Summary

**Purpose:** Task khatm hone par saaf summary + next action.

```
┌─────────────────────────────────┐
│  ✓ Task complete                │
│  ─────────────────────────────  │
│  Kya hua:                       │
│  • Form bhar diya gaya          │
│  • Submit aapke approval se hua │
│  • 6 steps lage, ~40 second     │
│                                 │
│  [ 📋 Poori history dekho ]     │
│  [ ➕ Naya task ]               │
│                                 │
│  (Fail case:)                   │
│  ✕ Task ruk gaya                │
│  Reason: Page par button nahi   │
│  mila (step 5 par).             │
│  [ 🔁 Dobara try karo ]         │
│  [ 👁 Khud karo ]               │
└─────────────────────────────────┘
```

| Element | Behavior |
|---|---|
| Summary bullets | Agent khud banata hai — kya complete, kya bacha |
| Stats | Steps used, time taken |
| Next actions | History / New task (success) · Retry / Takeover (fail) |

---

### S6 — Android: Browser Home

**Purpose:** Phone mein AI-controlled browser ka ghar — address bar + goal bar ek saath.

```
┌─────────────────────────┐
│ ← →  🔒 example.com  ⋮  │
│ ┌─────────────────────┐ │
│ │ 🤖 Agent ko bolo:    │ │
│ │ "Is form mein..."    │ │
│ └─────────────────────┘ │
│ [        Start →       ] │
│                         │
│  (WebView page yahan)   │
│                         │
│  Page content...        │
│                         │
├─────────────────────────┤
│ 🏠 Home   🕘 History  ⚙ │
└─────────────────────────┘
```

| Element | Behavior |
|---|---|
| Address bar | Normal browser typing/navigation; back/forward/reload |
| Goal bar | WebView ke upar chip — goal likho, Start dabao |
| Bottom nav | Home / History / Settings — 48px+ targets |
| WebView | Agent isi WebView ko drive karta hai (DOM bridge + touch) |

---

### S7 — Android: Running (Overlay + Steps Drawer)

**Purpose:** Browser dekhte hue live steps — page band kiye bina progress dikhe.

```
┌─────────────────────────┐
│ ← →  🔒 example.com  ⋮  │
│ ┌─────────────────────┐ │
│ │ ● Form bhar raha    │ │
│ │   hai…  Step 4/30   │ │
│ │ [Takeover] [Stop]   │ │
│ └─────────────────────┘ │
│  (WebView page dikhta  │
│   rahe neeche)          │
│                         │
│  ≡ Steps (upar swipe)   │
│  ✓ Page khola           │
│  ✓ Form mila            │
│  ● Email bhar raha hai… │
├─────────────────────────┤
│ 🏠 Home   🕘 History  ⚙ │
└─────────────────────────┘
```

| Element | Behavior |
|---|---|
| Status chip | WebView ke upar floating — current step + Step n/30 |
| Takeover / Stop | Chip ke andar hi, thumb zone mein; takeover par chip hat jata hai, page user ka |
| Steps drawer | Neeche se upar swipe — poori timeline (S3 jaisi) |
| Background | App background ho to foreground service notification mein bhi status + Stop action |

---

### S8 — Android: Approval Bottom Sheet

**Purpose:** Sensitive action phone par — bada, saaf, ek haath se decision.

```
┌─────────────────────────┐
│  ⚠ Approval chahiye     │
│  ─────────────────────  │
│  Form submit hoga       │
│  example.com par        │
│  "Register" dabega      │
│                         │
│  ┌───────────────────┐  │
│  │ ✓ Haan, karo       │  │ ← 56px primary
│  └───────────────────┘  │
│  Is task ke liye allow  │
│  Is site ke liye allow  │
│  ┌───────────────────┐  │
│  │ ✕ Nahi             │  │ ← 56px deny
│  └───────────────────┘  │
│  Jawab na mile to hold  │
│  rahega.                │
└─────────────────────────┘
```

| Element | Behavior |
|---|---|
| Preview text | Action + site + element, 2–3 lines maximum |
| Buttons | Min 56px height; Allow primary upar, Deny neeche alag |
| Dismiss | Bahar tap = hold (deny nahi, auto-approve bhi nahi) — sheet wapas khul sakti hai |

---

### S9 — Android: Done / Failed

**Purpose:** Task khatm — summary + notification (app background tha to bhi).

```
┌─────────────────────────┐
│  ✓ Task complete        │
│  ─────────────────────  │
│  Form bhar diya, submit │
│  aapke approval se hua. │
│  6 steps · ~40 sec      │
│                         │
│  [ Poori history ]      │
│  [ Naya task ]          │
│                         │
│  (Notification bhi      │
│   jati hai background   │
│   task khatm hone par)  │
└─────────────────────────┘
```

Fail state S5 jaisi hi: reason + [Dobara try karo] [Khud karo].

---

### S10 — Android: History

**Purpose:** Pichhle sessions ki list — phone se bhi audit.

```
┌─────────────────────────┐
│  History                │
│  ─────────────────────  │
│  🔍 Search...           │
│                         │
│  ✓ Form fill            │
│    example.com · aaj    │
│  ✓ Price check          │
│    shop.com · kal       │
│  ✕ Booking adhoori      │
│    travel.com · kal     │
│                         │
│  (tap → session detail: │
│   steps + screenshots)  │
└─────────────────────────┘
```

Har item: status icon, goal ka short title, site host, date. Tap → detail (S12 ka mobile version).

---

### S11 — Web Dashboard: Sessions List

**Purpose:** Admin/Operator/Auditor ke liye saara history ek jagah (desktop, `max-w-7xl`).

```
┌──────────────────────────────────────────────────────┐
│  Browser Agent    Dashboard  History  Settings  👤   │
├──────────────────────────────────────────────────────┤
│  Sessions                       [+ Naya Task]         │
│  ┌────────┬──────────────┬──────────┬───────┬──────┐ │
│  │ Status │ Goal         │ Site     │ Steps │ Date │ │
│  ├────────┼──────────────┼──────────┼───────┼──────┤ │
│  │ ✓ Done │ Form bhara   │ ex.com   │ 6     │ aaj  │ │
│  │ ● Run  │ Price check  │ shop.com │ 4/30  │ aaj  │ │
│  │ ✕ Fail │ Booking      │ trav.com │ 12    │ kal  │ │
│  └────────┴──────────────┴──────────┴───────┴──────┘ │
│  Filters: [All] [Done] [Failed] [Mera]  🔍 search     │
└──────────────────────────────────────────────────────┘
```

| Element | Behavior |
|---|---|
| Table | Status, goal, site, steps, date, client (extension/android icon) |
| Filters/search | Status chips + text search (tenant-scoped hamesha) |
| Row click | S12 session detail |
| Role-based | Viewer ke liye "Naya Task" button nahi dikhta |

---

### S12 — Session Detail / Replay

**Purpose:** Ek task ki poori recording — steps timeline + screenshots (Auditor ke liye core screen).

```
┌──────────────────────────────────────────────────────┐
│  ← Sessions    Form fill — example.com       ✓ Done  │
├──────────────────────────────────────────────────────┤
│  Goal: "Is form mein details bhar do"                │
│  Client: Extension · Steps: 6 · Time: ~40s           │
│  ────────────────────────────────────────────────────│
│  Timeline              │  Screenshot (step)           │
│  ✓ 1 Page khola        │  ┌────────────────────────┐  │
│  ✓ 2 Form mila         │  │  (us step ka screenshot)│  │
│  ✓ 3 Naam bhara        │  └────────────────────────┘  │
│  ✓ 4 Email bhara       │  Step select karne par       │
│  ✓ 5 Approval diya     │  screenshot badal jata hai   │
│  ✓ 6 Submit hua        │                              │
└──────────────────────────────────────────────────────┘
```

Mobile par: timeline upar, screenshot neeche (stacked).

---

### S13 — Web Dashboard: Settings

**Purpose:** Admin controls — domain policy, approval defaults, devices, usage.

```
┌──────────────────────────────────────────────────────┐
│  Settings                                             │
├──────────────────────────────────────────────────────┤
│  Domain Policy                                        │
│  Allowed:  example.com            [Remove]            │
│  Blocked:  bank.com (default)     [Remove]            │
│  [+ Domain add karo]                                  │
│                                                       │
│  Approval Defaults                                    │
│  ☑ Payment par hamesha poochho                        │
│  ☑ Submit par hamesha poochho                         │
│  ☐ "Always allow" rakho (discourage)                  │
│                                                       │
│  Connected Devices                                    │
│  🧩 Chrome Extension — Connected   [Disconnect]       │
│  📱 Android App — Connected        [Disconnect]       │
│                                                       │
│  Usage (is mahine)                                    │
│  Steps: 1,240 / 5,000  ████████░░░░ 25%               │
│  [Plan upgrade dekho →]  (limit warn: 80% par banner) │
└──────────────────────────────────────────────────────┘
```

| Section | Behavior |
|---|---|
| Domain Policy | Admin add/remove; sensitive defaults (banking/medical) pehle se blocked |
| Approval Defaults | Toggles; "Always allow" default OFF, enable par warning text |
| Devices | Extension/Android connection status + revoke |
| Usage | Progress bar + plan info; 80% par warning banner har jagah |

---

### State Matrix (Har Screen Par)

| State | Dikhega kahan | Behavior |
|---|---|---|
| Loading | S3/S7 (step chal raha), S11 (list) | Skeleton/spinner + status text, kabhi blank nahi |
| Empty | S2 (koi history nahi), S10, S11 | Friendly message + primary CTA ("Pehla task shuru karo") |
| Error | Sab | Reason human-readable + [Dobara try karo] — technical jargon nahi |
| Blocked domain | S2/S6 | Start disabled + reason chip ("Ye domain admin ne block kiya hai") |
| Waiting approval | S3/S7 + S4/S8 | Steps ruk jate hain, approval UI saamne; timeout par hold |
| Takeover | S3/S7 | Turant control user ko; "Resume" option jab user chahe (P1) |

---

### Visual Reference

`Visual Wireframe (Appendix A)` isi folder mein hai — sabhi key screens (S2, S3, S4, S6/S7, S8, S11, S13)
ek hi page par phone/frame mockups mein. Browser mein khol kar layout feel check kar sakte ho.
Final design is wireframe ke layout par banege — elements ki jagah aur hierarchy yahi rahegi.



---

---

# Part 7: REA Reverse-Engineering — Muse Browser Extension (v2.1.75)

> **Date:** 10 Dec 2026 · **Tool:** REA CLI v7.0.0 (`rea analyze-javascript-application`)
> **Target:** `Muse from Meta` Chrome extension v2.1.75 — local Chrome profile se mila artifact
> (`~/.config/google-chrome/Default/Extensions/jnakhhjmpmoohbjgfccbccfoifnmbdjd/2.1.75_0/`)
> **Evidence:** 61 files inventoried, 9 JS parsed, 219,027 AST nodes, 126 findings, 138 graph nodes, 203 edges.
> REA MCP is session mein connected nahi tha — CLI se analysis chala (`--detail summary --evidence_output`), jo skill ke hisaab se valid evidence path hai.

> **Re-audit (11 Dec 2026):** same artifact (v2.1.75, sha256 `801851fa…7c52`) par REA 7.0.0 dobara chalaya — **61 files / 9 JS / 219,027 AST nodes / 126 findings: bilkul reproduce hue**, semantic limits 10x badhane par bhi same. `wasm-objdump` se **25,080 functions, 102 exports, 95 imports** confirm. `background.js` mein `Noise_XX_25519_AESGCM_SHA256`, `hatch.metaaivm.com/v1/noise`, `notary_token` aur §7.3-D ke routes (`/chat/stream`, `/fs/upload`, `/api/session/list`, …) present. Manifest permissions/host list same. **Limit:** REA coverage `partial` (semantic graph truncated, 2 sources `limited`; static analysis runtime execution prove nahi karta) — "26 endpoints" ka exact count is run mein alag se gina nahi gaya, sirf sample routes verify hue.

## 7.1 Artifact inventory (asli extension structure)

| File | Size | Role |
|---|---|---|
| `background.js` | 403,873 B | Service worker — brain. CDP bridge, native-messaging client, tab-group management |
| `overlay.js` | 28,454 B | Page overlay UI (agent jo kar raha hai uski visual layer) |
| `assets/panel-*.js` | 51,800 B | Sidepanel UI (chat/goal/steps) |
| `assets/confirm-*.js` | 2,279 B | Approval confirm page (S4 jaisa) |
| `assets/setup-*.js` | 1,408 B | Pehli baar setup/pairing page (S1 jaisa) |
| `assets/hatch_browser_core_wasm_bg-*.wasm` | **6,508,768 B** | **Rust wasm-bindgen core** (`hatch_browser_core`) — debugger-delivery, tab admission logic WASM mein |
| `manifest.json` | 2,098 B | MV3, min Chrome 137 |

## 7.2 Manifest permissions (security-relevant)

- `permissions`: `debugger`, `tabs`, `tabGroups`, `webNavigation`, `storage`, `alarms`, `declarativeNetRequest`, `nativeMessaging`, `sidePanel`, `contextMenus`
- `optional_permissions`: `management`
- `externally_connectable` + `host_permissions` sirf 6 Muse domains: `hatch.ecto1.ai`, `hatch.club`, `hatch.meta.ai`, `agent.meta.ai`, `muse.ai`, `production.museai.com`
- CSP: `script-src 'self' 'wasm-unsafe-eval'` — WASM core ke liye unsafe-eval allowed

## 7.3 Architecture jo REA ne prove kiya (evidence-backed)

### A. Teen layers, bilkul humare design jaisi
1. **Service worker** (`background.js`, 404KB) — CDP commands, `chrome.debugger` attach/detach, tab groups
2. **WASM core** (6.5MB Rust) — `__wbindgen` 92×, `wasm_bindgen` 19× JS mein; WASM exports mein `debuggerDeliveryForAdmittedTab`, `attach`, `send`, `close` — yaani **tab admission + CDP routing ka core Rust/WASM mein hai**
3. **Sidepanel + overlay + confirm/setup pages** — UI layers alag bundles mein

### B. CDP usage (exact methods found in background.js)
`Runtime.evaluate` ×8 · `Page.getFrameTree` ×7 · `Page.createIsolatedWorld` ×7 ·
`Page.addScriptToEvaluateOnNewDocument`/`removeScript...` ×4 · `Input.dispatchMouseEvent` ×2 ·
`Input.dispatchKeyEvent` ×1 · `Input.setIgnoreInputEvents` ×2 · `Runtime.callFunctionOn` ×1 ·
`Emulation.setDeviceMetricsOverride`/`clear...` · `Emulation.setFocusEmulationEnabled` ·
`Page.enable` · `Page.handleJavaScriptDialog` · `Page.javascriptDialogOpening`

**Key pattern — Screencast streaming:** `Page.startScreencast` (jpeg, quality/maxWidth) + `Page.screencastFrame`/`Ack` + `stopScreencast` — yaani browser khud **live frames stream** karta hai jab user ko dikhana ho. Ye Muse ke "tum live dekh sakte ho" wale experience ka engine hai. Ek wrapper `sendCommand` ko intercept karke per-tab routing karta hai (session tracking).

### C. Connection: nativeMessaging + Noise protocol (sabse bada finding)
- `chrome.runtime.connectNative(host)` — extension ek **native host process** se baat karta hai (wo host Muse VM par hota hai)
- Connection URL: **`wss://hatch.metaaivm.com/v1/noise?request_id=...&notary_token=...`**
- Yaani extension → hatch.metaaivm.com tak **Noise encrypted tunnel**; `notary_token` per-request attestation ke liye set hota hai
- WebSocket ×3 hits background.js mein — ek hi class native client + WS dono manage karti hai (fallback/dual path)

### D. REA graph se mila internal API surface (26 endpoints)
Native host ke upar HTTP-like routes (extension inko "exposes" karta hai host ke liye):
`/chat/stream`, `/chat/history`, `/chat/history-window`, `/chat/cancel`, `/chat/subscribe`,
`/api/session/list`, `/api/session/list/{id}`, `/api/ping`, `/api/chat/themes`,
`/fs/stat`, `/fs/upload`, `/identity`, `/identity/subscribe`, `/version`
Network-namespace calls: `chat.history`, `chat.history_window`, `chat.cancel`, `sessions.list`, `sessions.get`, `connection.ping`, `identity`, `muse.status`, `muse.pairing`, `tasks`

**Matlab:** extension host ko *browser primitives* deta hai (fs, session, chat stream) — asli agent brain host/VM par hai. Bilkul humara Part 3 design: extension = haath, backend = brain.

### E. Chrome APIs jo asal mein use hote hain (counts)
`chrome.debugger` ×22 · `tabGroups` ×12 · `alarms` ×9 · `declarativeNetRequest` ×5 (header rewriting) · `webNavigation` ×4 · `sidePanel` ×2 · `storage.session` (protectedTabs) — worker-lifetime trap se bachne ke liye session storage use kiya gaya hai, jaisa RESEARCH §2 mein bola tha.

## 7.4 Hamare design ke liye REA lessons (part 1–6 updates)

1. **WASM core pattern validate hua:** Muse extension ka heavy logic (tab admission, CDP routing) Rust→WASM mein hai. Hum chaahein to extension ka DOM-snapshot/ref logic bhi Rust→WASM mein rakh sakte hain — backend Rust hai to same language reuse, types shared.
2. **Screencast = live preview ka sahi tareeka:** `Page.startScreencast` jpeg frames — humare S3-preview design se alag, ye real-time hai. Hamare liye: live preview ke liye screencast, history ke liye local disk (dono paths valid hain).
3. **Native host + encrypted tunnel:** Muse extension seedha internet nahi jaata — pehle native host, phir Noise tunnel. Hamare liye simpler: extension seedha backend WS (JWT) — lekin attestation concept (per-request token) security section mein add karna chahiye.
4. **`createIsolatedWorld` ×7:** content-script isolation ke liye — page ke JS se alag world. Humara content-script extractor bhi isolated world mein chalna chahiye (CSP/page interference kam).
5. **`addScriptToEvaluateOnNewDocument`:** navigation se pehle script inject — observer ko page load se pehle ready rakhne ke liye. Humare Android DomBridge ke liye bhi same concept (WebViewClient onPageStarted par inject).
6. **UI bundles alag-alag hain** (panel/confirm/setup/overlay) — humare wireframe S1–S5 exactly inhi 4 surfaces par map hote hain. Design confirm.

## 7.5 WASM Core Deep-Dive — `hatch_browser_core_wasm` (6.5 MB, Rust → wasm-bindgen)

> **Method:** REA `inspect-wasm-artifact` ke liye WABT (`wasm2wat`/`wasm-objdump`) chahiye hota hai — is machine par WABT installed nahi hai, isliye REA ka WASM inspection route yahan unavailable raha. Iske bajaye WASM binary ke strings/exports manually extract kiye gaye. **Ye REA Evidence nahi hai — ye ordinary shell strings observation hai** (skill rule: sirf actual REA output ko REA Evidence label karo). Exports list wasm-bindgen naming se definitive hai, lekin andar ka logic (algorithms) strings se establish nahi hota.

### Exports map (28 `browsercore_*` functions)

| Function | Kaam (naam se + struct evidence se) |
|---|---|
| `browsercore_new` / `browsercore_free` | Core object lifecycle (wasm-bindgen ctor/dtor) |
| `browsercore_create` | Naya browser task/session bbanana |
| `browsercore_createTaskPageGroup` | Task ke liye Chrome **tab group** banana (manifest mein `tabGroups` permission isi ke liye) |
| `browsercore_identity` | Is core instance ki identity (binding id / browser instance id) |
| `browsercore_beginExecute` / `browsercore_beginExecuteHost` | **Agent loop ka execution step shuru karna** — host (native process) ki taraf command dispatch |
| `browsercore_beginClose` / `browsercore_shutdown` | Task/session band karna |
| `browsercore_cancel` | Chalta hua execute cancel karna |
| `browsercore_replyCapabilities` | Host ko apni capabilities reply karna (setup/pairing time) |
| `browsercore_requestHeaders` | declarativeNetRequest header rules host se maangna |

### Policy engine (WASM core ka aadha hissa — 3 policy systems)

| Policy | Exports | Struct evidence |
|---|---|---|
| **Header policy** | `enableHeaderPolicy`, `setHeaderPolicy`, `headerPolicyRules`, `headerPolicyInventory` | `HeaderPolicyReceipt`, `ResolvedRule {id, name, value, domain, path_prefixes, excluded_domains, exempt_domains, documents_only}`, `header_policy_revision` |
| **Blocked policy (site blocklist)** | `enableBlockedPolicy`, `setBlockedPolicy`, `blockedPolicySite`, `blockedPolicyInventory`, `blocklistInfo`, `setBlocklistFilter` | `SitePolicyBlocked {host, sites}`, `blocked_policy_revision` |
| **Navigation consent** | `enableNavigationConsent`, `setNavigationPolicy`, `navigationInventory`, `screenNavigation`, `prescreenUrl` | `NavigationConsentMode {enforced}`, `PendingNavigation {navigation_id, destination_origin, policy_revision, allowed/denied/expired/cancelled/takeover/retired/policy_removed}`, `control_epoch`, `outcome_sequence` |

### Input / card / page structs (strings se)

- `CommandReport`, `HostCommandRequest` — command lifecycle types (JS ko `__wbg_new`/`free` imports)
- `cardFillKeyIsLive` — card form-fill ke liye live key check (payment privacy!)
- `PageStorageMode {shared, ephemeral}`, `PageOwnerScope`, `nativePage`, `generation`, `browserContextId`, `PagePrepareRequest`, `selfFqdn`
- `browser_instance_id`, `expected_browser_instance_id`, `revision`, `expected_policy_revision`, `expected_control_epoch` — **optimistic concurrency**: har policy update revision/epoch check ke saath (stale write impossible)
- Typing profile: `typingSpeed`, `inputProfile`, `isingSpeedinputProfileopenBrowserApiError` — type karne ki speed/profile human-like (bot detection avoid)

### WASM core ka matlab hamare liye

- Muse extension ka **policy + task lifecycle logic Rust/WASM mein hai** — JS sirf transport hai. Humare liye same pattern: extension side ka ref/snapshot logic Rust→WASM (shared crates backend ke saath) — types ek jagah, dono taraf same.
- **Policy revision/epoch optimistic locking** — hamare Part 3 ke domain policy + approval grants mein same pattern lena chahiye (concurrent admin edits clash nahi honge).
- `cardFillKeyIsLive` — payment card fill karne se pehle live-key check: hamare approval flow mein card fields ke liye similar "live hai ya nahi" gate add kar sakte hain.

## 7.6 Native Host — `com.meta.muse.endo` (search result: NOT INSTALLED locally)

> **Method:** `background.js` mein `chrome.runtime.connectNative(hostName)` ke liye host name string extract kiya gaya, phir standard native-messaging directories mein registration file dhundhi gayi.

- **Host name:** `com.meta.muse.endo` (background.js mein literal mila)
- **Registration checked:** `~/.config/google-chrome/NativeMessagingHosts/`, `~/.config/chromium/NativeMessagingHosts/`, `/etc/chromium/native-messaging-hosts/`, `/etc/opt/chrome/native-messaging-hosts/`, `/usr/lib/chromium/native-messaging-hosts/`, Brave NativeMessagingHosts — **`com.meta.muse.endo.json` kahin nahi mila**
- **Matlab:** Is machine par native host **installed/registered nahi hai** — extension install hai lekin host pairing/setup complete nahi hua (ya host kisi aur jagah se aata hai jo is profile mein register nahi hua). Isliye native host binary par REA chalana abhi possible nahi — **target unavailable hai, substitute target par nahi gaya** (skill rule).
- **Host ka role (jo establish hai):** Extension → `connectNative("com.meta.muse.endo")` → local host process → `wss://hatch.metaaivm.com/v1/noise` tunnel (Part 7.3C). Messages `endo.show` type ke hain (background.js mein `this.#m({type:"endo.show", version:1})` mila). Retry/backoff strings: `muse.endoRetry`, `muse.endoSeen`, `muse.endoRetryMs` (5s base, 300s cap, 0.5 jitter).
- **Pairing strings:** `hatch_extension_pairing_no_vms`, `hatch_extension_pairing_no_match` — pairing fail ke cases code mein handle hain.

**Next step jab host mile:** pehle host binary ka path `com.meta.muse.endo.json` registration se milega, phir us par `rea analyze` chalega (native binary path — `inspect_wasm_artifact` nahi, wo sirf WASM ke liye hai). Abhi ke liye ye item checklist mein blocked marked hai (Section 9 final gate mein iska koi impact nahi — hamara product native host nahi use karega, extension seedha backend WS par hoga).

---

## 7.7 REA WASM Inspection — Proper Run (WABT Installed, 10 Dec)

> **Setup:** `sudo apt` bina terminal ke nahi chala (password required) — isliye **WABT 1.0.42 linux-x64** official GitHub release user-space mein download kiya (`/tmp/opencode/wabt/`), sha256 checksum verify karke (`84895407...26131` OK). System par koi change nahi.
> **REA command:** `REA_WABT_BIN_DIRECTORY=/tmp/opencode/wabt/wabt-1.0.42/bin rea inspect-wasm-artifact <wasm> --glue_paths background.js`

### REA verdict (evidence-backed)

- **Module validated:** `validation: valid`, `confidence: observed`, `authority: shipped-artifact`
- **Glue association proven:** `background.js` mein `/assets/hatch_browser_core_wasm_bg-2kqPw6n0.wasm` literal (line 1, col 30967) → wasm file se basename-candidates association. Yaani background.js hi is WASM ko load karta hai — static literal evidence.
- **Bonus finding:** background.js mein ek aur WASM reference mila — **`zstd`** (2 unresolved references + `/assets/zstd-BYwtcF5T.wasm`) — zstd compression WASM ke liye use hota hai (screencast frames / snapshot compression ke liye plausible, lekin runtime loading REA ne establish nahi kiya — limitation mein likha hai).
- **REA limitation (honest):** Full interface decode output budget exceed kar gaya (WAT ~154 MB for 25K functions) — REA ne `resource_constraint` ke saath refuse kiya, budget 268 MB tak badhaya phir bhi exceed. Isliye typed interface entries REA se nahi mile; neeche wale exports WABT `wasm-objdump` se liye gaye hain (same tool jo REA internally use karta hai, lekin ye REA Evidence nahi — WABT observation hai).

### WASM module structure (WABT wasm-objdump -h)

| Section | Count | Size |
|---|---|---|
| Type | 212 | 0x6bf |
| Import | 95 | 0x19aa |
| Function | **25,080** | 0x6405 (signatures) |
| Table | 2 | — |
| Memory | 1 | — |
| Global | 1 | — |
| Export | **102** | 0x10f2 |
| Code | 25,080 | 0x5929d6 (~5.8 MB) |
| Data | 2 | 0x97a80 |
| Custom | `producers`, `target_features` | — |

**Matlab:** 25,080 functions ka Rust code — ye koi chhota helper nahi, poora **browser-core engine** hai (policy engine + serialization + task lifecycle). `producers` custom section mein Rust/wasm-bindgen version hoga (dekhna baaki — wasm-objdump -x mein detail milti hai).

### Exports — poora map (102 total, named ones)

**browsercore_* (28)** — Part 7.5 mein detail.

**commandreport_* (serialization/reporting) — NAYA**

| Export | Kaam |
|---|---|
| `commandreport_encode` / `encodeCompact` | Command report encode karna (compact = bandwidth optimized) |
| `commandreport_encodeReply` / `encodeNativeFacts` / `encodeNativeFactsReply` | Host ko reply encode karna |
| `commandreport_awaitSettlement` | Command settle hone ka wait |
| `commandreport_inspect` | Report inspect/debug |
| `commandreport_centralBlackholeSideband` | **Central blackhole policy sideband** — wahi "scary" policy jo mouse.dev blog mein mili thi! Ab confirm: ye command reports ke saath sideband data hai |
| `commandreport_navigationSideband` | Navigation policy sideband |

**decode*/encode* (protocol serialization)**

| Export | Kaam |
|---|---|
| `decodeHostCommand` / `decodeRequest` / `decodeReport` | Host commands/requests decode |
| `decodePagePrepare` / `decodePageCloseRequest` / `decodePageCloseReceipt` | Page lifecycle messages |
| `encodeRequest` / `encodePageCloseRequest` / `encodePageCloseReceipt` | Reverse direction |

**hostcommandrequest_*** — `hostcommandrequest_request`, `hostcommandrequest_withBudget` — host command request builder, budget ke saath (resource limits inbuilt!).

**Imports (95)** — sab `./hatch_browser_core_wasm_bg.js.__wbg_*` (wasm-bindgen glue): `attach`, `send`, `close`, `abandon`, `debuggerDeliveryForAdmittedTab`, `page_new`, `commandreport_new`, `browsercore_new`... Yaani JS glue engine ko **host capability** deta hai (tab delivery, send/close), engine khud policy/serialization/logic rakhta hai.

### Hamare Rust design ke liye final REA lessons (7.4 mein add)

7. **Serialization engine alag crate:** Muse ne encode/decode ko WASM exports banaya hai (compact + native-facts variants) — humare Rust backend mein bhi protocol codec ek alag module/crate hoga, taaki extension (TS) aur Android (Kotlin) dono same wire format use karein bina drift ke.
8. **Budget inbuilt:** `withBudget` — har host command resource budget ke saath. Hamare `maxSteps` (FR-S3) ka extension: per-command timeouts + payload caps design mein add karna.
9. **zstd compression:** Screenshots/snapshots compress karne ke liye zstd WASM — hamare liye: screenshot upload se pehle zstd/quality compress (disk + latency dono kam). Rust mein `zstd` crate available hai.
10. **Central blackhole sideband confirm:** Policy enforcement reporting sideband se hota hai — hamare ApprovalService ko bhoolna nahi chahiye: har policy decision ledger mein sideband record hoga (allowed/denied/expired ke saath, Part 7.5 navigation outcomes jaisa).

---

## 7.8 REA Retry with System WABT (10 Dec, Part 2) — Evidence + Tool Limits

> **Trigger:** User ne bola "retry karo maine unlock nahi kara tha" — pehle WABT user-space mein tha (`/tmp/opencode/wabt`), ab **system-wide install** hua:
> `sudo pacman -S wabt` → **wabt 1.0.42-2** (`/usr/bin/wasm2wat`, `/usr/bin/wasm-objdump`, `/usr/bin/wasm-validate`), biometric approve ke saath. `rea doctor` se bhi confirm: Ghidra 12.2 configured hai is machine par (lekin `available: false` — Java 21.0.6 hai, REA ko JDK 25+ chahiye — config drift; hamare kaam se alag issue).

### REA command (system WABT ke saath)

```bash
REA_WABT_BIN_DIRECTORY=/usr/bin rea inspect-wasm-artifact <hatch_browser_core_wasm>
```

- Bina `REA_WABT_BIN_DIRECTORY` ke REA refuse karta hai: *"Set absolute REA_WABT_BIN_DIRECTORY to a directory that contains wasm-validate, wasm-objdump and wasm2wat from one WABT installation; each --version must report >=1.0.42 <1.1.0"* — system WABT set karne ke baad ye gate pass hua.
- REA ka output size pehle se measure kiya: `wasm2wat` full output **431,092,322 bytes (~411 MB)** hai is 25,080-function module ke liye; `wasm-objdump -x` sirf 3.98 MB.

### Retry matrix — kya hua har attempt mein (honest record)

| # | Settings | Result |
|---|---|---|
| 1 | Default budgets (32 MB output) | `resource_constraint` — REA ne partial evidence diya: `validation: valid`, `confidence: observed`, `authority: shipped-artifact`, captured types head. **Crash nahi.** |
| 2 | `--max-output-bytes 536870888` (512 MB max) | **Node process OOM crash** (`FATAL ERROR: Zone Allocation failed`, exit 134) ~3 sec mein, ~100 MB heap par |
| 3 | + `node --max-old-space-size=12288` | Same crash, same ~100 MB — parent process flag worker ko nahi gaya |
| 4 | Interface budget default + output 512 MB | Same crash |
| 5 | + `REA_REGEX_WORKER_HEAP_REQUEST_MIB=8192` (env var REA ke andar mila: `cliOutput-DEsabM4I.js` mein `environment: "REA_REGEX_WORKER_HEAP_REQUEST_MIB"`, default 128 MiB) | **Same crash** — env var ka bhi koi asar nahi hua |

**Root cause (code evidence se):** REA high-budget path mein WAT text (431 MB) ko ek **regex-matching worker** (`RegexMatcher` / `spawnRegexWorker` in `binary-Bz7oTVIk.js`, `resourceLimits: { maxOldGenerationSizeMb: heapMiB }`) se scan karta hai. Heap request setting `regex.worker_heap_request_mib` se aata hai (default 128, seed `heap.heapMiB` parent ke `--max-old-space-size` se) — lekin is build mein worker heap parent flag/env dono se upar nahi bada (coded override path tested, no effect observed). **Ye REA ki tool-limit hai is module size par, input ki galti nahi** — skill rule ke hisaab se substitute target par gayi nahi; neeche WABT-observed data alag label ke saath diya hai.

### zstd WASM — REA se COMPLETE inspection SUCCESS (evidence-backed)

Chhote module par REA poori tarah chala: `rea inspect-wasm-artifact zstd-BYwtcF5T.wasm` (316 KB) → **exit 0, evidence_id `ev_70fe1f19...`**, `validation: valid`, `confidence: observed`, `authority: shipped-artifact`, `interface.state: complete`.

| Section | Count |
|---|---|
| Type / Import / Function / Table / Memory / Global | 37 / 5 / 239 / 1 / 1 / 1 |
| Export / Elem / DataCount / Code / Data | **18** / 1 / 29 / 239 / 29 |

- **Exports (18):** `f` (memory, min 512 pages = 32 MB window), `g`–`w` (17 functions, sab minified single-letter names — signatures: `t` = (i32×6)->i64, `u` = (i32×5)->i64, `n` = (i32,i32)->i32, `w` = (i32,f64)->nil, baaki chhote)
- **Imports (5):** sab module `a`, names `a`–`e` (minified host glue — JS se callbacks)
- **Matlab:** zstd decompressor/compressor ka minified WASM build hai — Part 7.7 ka "zstd WASM reference" ab REA-proven complete hai.

### Main WASM (`hatch_browser_core_wasm`) — WABT-observed exports taxonomy (102 total, REA partial evidence + wasm-objdump)

> `wasm-objdump -x` se liya gaya — **WABT observation hai, REA Evidence nahi** (7.8 ki tarah clearly labeled). REA ka partial evidence (retry 1) module validity confirm karta hai, exports list REA se nahi aayi.

**prefix counts:** browsercore 26 · (void/misc) 20 · page 11 · wasm_bindgen closure helpers 9 · commandreport 9 · taskpagegroup 6 · pageclosure 2 · hostcommandrequest 2 · taskpagegroupretirement 1 · setInputProfile 1 · pendingcommand 1 · pendingpageconnection 1 · pageremoval 1 · pageaccess 1 · memory 1 · hostInventoryFields 1 · encode/decode 6 (encodeRequest, encodePageCloseRequest, encodePageCloseReceipt, decodeRequest, decodeReport, decodePagePrepare, decodePageCloseRequest, decodePageCloseReceipt, decodeHostCommand)

**Naye domains jo pehle list mein nahi the:**
- **`page_*` lifecycle (11):** `page_beginConnect`, `page_beginDisconnect`, `page_beginReconnect`, `page_beginClose`, `page_beginExecute`, `page_updateState`, `page_remove`, `page_replyCapabilities`, `page_task`, `page_reference`, `page_lifecycleReference` — page connection lifecycle state machine
- **`pageaccess_chromeDebugger`** — page access gate sirf chromeDebugger capability se
- **`pendingcommand_awaitReport`**, **`pendingpageconnection_awaitReference`** — async settlement awaiters
- **`hostInventoryFields`** — host inventory fields expose karta hai JS ko
- **`setInputProfile`** — typing profile setter (7.6 ka `typingSpeed`/`inputProfile` struct yahin se set hota hai)

**Imports (WABT-observed, 95 unique `__wbg_*` names):** `attach`, `send`, `close`, `abandon`, `debuggerDeliveryForAdmittedTab` (sirf admitted tabs ko CDP delivery — policy!), `browsercore_new`, `commandreport_new`, `hostcommandrequest_new`, `page_new`, `crypto.getRandomValues`, `instanceof Map/ArrayBuffer/Uint8Array` — **JS glue engine ko capability deta hai, engine khud policy/serialization rakhta hai** (7.8 lesson confirm).

**Custom sections:** `producers` (wasm-objdump ne name dikhaya, values nahi — REA full interface ke bina clear nahi), `target_features` = **bulk-memory, bulk-memory-opt, call-indirect-overlong, multivalue, mutable-globals, nontrapping-fptoint, reference-types, sign-ext** (modern Rust wasm32 target features). **Name section NAHI hai** — functions anonymous hain, isliye wasm-objdump `-d` mein sirf `func[95]`, `func[96]`... indices dikhte hain. REA ka typed interface bhi names ke bina sirf signatures de pata — isiliye high-budget crash ke baad WABT-observed route sahi fallback hai.

**Producers strings (binary strings se):** `/rustc/8bab26f4f68e0e26f0bb7960be334d5b520ea452/library/alloc/...` paths mile — Rust stdlib ke andar ke paths hain (compiler version hash `8bab26f4...`), lekin ye strings observation hai, REA evidence nahi.

### Native host — final status (is retry mein bhi)

- Chrome + **Brave dono** mein extension 2.1.75 installed hai; `com.meta.muse.endo` string sirf extension bundles mein hai (2.1.68 aur 2.1.75 dono).
- **Koi** `NativeMessagingHosts` dir mein `com.meta.muse.endo.json` nahi (Chrome/Brave dono khaali), system-wide saare `*NativeMessagingHosts*/*.json` search bhi khaali, koi Muse desktop app/flatpak nahi, koi endo process nahi chalta.
- **Conclusion (unchanged):** host is machine par **installed/registered hi nahi hua** — setup/pairing complete nahi. Jab user muse.ai se extension connect karega tab registration + binary milegi; tab `rea analyze` chalega. Iska hamare product design par **koi impact nahi** (hum native host nahi use karenge).

### 7.8 Unknowns — update

- ~~REA `inspect-wasm-artifact` ke liye WABT chahiye jo is machine par nahi hai~~ → **RESOLVED (10 Dec):** WABT 1.0.42-2 system pe install hai; REA ne module validate kiya + zstd par complete inspection di; main module (25K functions, 431 MB WAT) par REA high-budget path **worker OOM** de raha hai — ye REA tool-limit hai, exports WABT-observed diye gaye hain (upar).
- WASM core ke andar exact algorithm abhi bhi decompile nahi hua (exports + structs + imports mile — behavior mission/runtime evidence se hi establish hoga).

---

## 7.9 Unknowns (REA ne jo establish nahi kiya — honest list)

- Native host binary (`com.meta.muse.endo`) ka andar kya hai — host name mila (Part 7.6) lekin registration file is machine par nahi hai, isliye host binary available hi nahi hua; REA analysis uske milne par hoga
- `hatch.metaaivm.com` tunnel ke andar ka protocol traffic (runtime evidence chahiye hoga)
- `declarativeNetRequest` rules exact kya hain (dynamic rules runtime par bante hain)
- WASM core ke andar exact algorithm (exports + structs mile — Part 7.5 — lekin andar ka logic decompile nahi kiya; REA `inspect-wasm-artifact` ke liye WABT chahiye jo is machine par nahi hai)
- `avatar.muse.invalid` URL ka use (avatar rendering lagta hai, confirm nahi)

---


# Appendix A: Visual Wireframe

Upar wale Part 6 (Wireframe Spec) ka visual version. Neeche diya HTML source ek alag file (jaise `wireframe.html`) mein save karke browser mein kholo — saari key screens (S2, S3, S4, S5, S6/S7, S8, S11, S12, S13) mockup frames mein dikhengi.

```html
<!doctype html>
<html lang="hi">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Browser Agent SaaS — Wireframe</title>
<style>
  :root{
    --bg:#faf6ef; --paper:#fffdf8; --ink:#2b2118; --muted:#7a6a58;
    --line:#e7dccb; --accent:#b45f2d; --accent-ink:#fff7ee;
    --ok:#3d7a52; --warn:#b07d1e; --bad:#b0392e;
    --chip:#f3ead9; --radius:14px;
    font-family: "Inter",system-ui,-apple-system,"Segoe UI",sans-serif;
  }
  *{box-sizing:border-box}
  body{margin:0;background:var(--bg);color:var(--ink);line-height:1.45}
  header{max-width:1200px;margin:0 auto;padding:36px 20px 8px}
  h1{font-family:Georgia,"Times New Roman",serif;font-size:30px;margin:0 0 6px;font-weight:600}
  .sub{color:var(--muted);max-width:760px}
  .meta{font-size:12px;color:var(--muted);letter-spacing:.04em;text-transform:uppercase}
  main{max-width:1200px;margin:0 auto;padding:20px;display:grid;gap:28px}
  section{background:var(--paper);border:1px solid var(--line);border-radius:18px;padding:22px}
  section h2{margin:0 0 4px;font-size:19px;font-family:Georgia,serif;font-weight:600}
  section .desc{color:var(--muted);font-size:14px;margin:0 0 16px;max-width:820px}
  .row{display:flex;gap:20px;flex-wrap:wrap;align-items:flex-start}
  .phone{width:320px;max-width:100%;border:1.5px solid var(--ink);border-radius:26px;overflow:hidden;background:#fff}
  .panel{width:340px;max-width:100%;border:1.5px solid var(--ink);border-radius:16px;overflow:hidden;background:#fff}
  .desk{flex:1 1 560px;min-width:280px;border:1.5px solid var(--ink);border-radius:16px;overflow:hidden;background:#fff}
  .cap{font-size:12px;color:var(--muted);margin-top:8px;text-align:center}
  .bar{display:flex;align-items:center;gap:8px;padding:10px 14px;border-bottom:1px solid var(--line);background:var(--chip);font-size:13px}
  .bar .sp{flex:1}
  .body{padding:16px}
  .label{font-size:12px;color:var(--muted);text-transform:uppercase;letter-spacing:.05em;margin:14px 0 6px}
  .label:first-child{margin-top:0}
  textarea,input[type=text]{width:100%;border:1px solid var(--line);border-radius:10px;padding:12px;font:inherit;background:#fdfaf3;min-height:44px}
  textarea{min-height:76px;resize:vertical}
  .btn{display:flex;align-items:center;justify-content:center;min-height:48px;border-radius:12px;font-weight:600;font-size:15px;border:1px solid transparent;cursor:default;text-decoration:none}
  .btn.primary{background:var(--accent);color:var(--accent-ink)}
  .btn.ghost{background:#fff;border-color:var(--line);color:var(--ink)}
  .btn.deny{background:#fff;border-color:var(--bad);color:var(--bad)}
  .btn.small{min-height:38px;font-size:13px;border-radius:9px;padding:0 12px}
  .stack{display:grid;gap:10px}
  .chip{display:inline-flex;align-items:center;gap:6px;background:var(--chip);border:1px solid var(--line);border-radius:999px;padding:4px 10px;font-size:12px}
  .status{font-size:14px}
  .status b{color:var(--accent)}
  .steps{list-style:none;margin:10px 0;padding:0;display:grid;gap:8px;font-size:14px}
  .steps li{display:flex;gap:8px;align-items:flex-start}
  .ic{flex:0 0 20px;height:20px;border-radius:50%;display:grid;place-items:center;font-size:12px;border:1px solid var(--line);background:#fff}
  .ic.done{background:var(--ok);border-color:var(--ok);color:#fff}
  .ic.now{border-color:var(--accent);color:var(--accent);animation:pulse 1.2s infinite}
  .ic.lock{color:var(--warn);border-color:var(--warn)}
  @keyframes pulse{0%,100%{transform:scale(1)}50%{transform:scale(1.15)}}
  .note{font-size:12px;color:var(--muted)}
  .divider{border-top:1px solid var(--line);margin:16px 0}
  .hist{list-style:none;margin:0;padding:0;display:grid;gap:10px;font-size:14px}
  .hist li{display:flex;justify-content:space-between;border:1px solid var(--line);border-radius:10px;padding:10px 12px;background:#fdfaf3}
  .hist .s-ok{color:var(--ok);font-weight:600}.hist .s-run{color:var(--accent);font-weight:600}.hist .s-fail{color:var(--bad);font-weight:600}
  .webview{min-height:240px;background:repeating-linear-gradient(#fffdf8,#fffdf8 26px,#f7f0e0 26px,#f7f0e0 27px);padding:14px;font-size:13px;color:#6b5b47}
  .sheet{border-top:2px solid var(--ink);background:#fff;padding:18px 16px 20px}
  table{width:100%;border-collapse:collapse;font-size:14px}
  th,td{border-bottom:1px solid var(--line);padding:10px 8px;text-align:left}
  th{color:var(--muted);font-size:12px;text-transform:uppercase;letter-spacing:.04em}
  .badge{display:inline-block;padding:2px 9px;border-radius:999px;font-size:12px;font-weight:600}
  .b-ok{background:#e5f0e8;color:var(--ok)} .b-run{background:#f7e8d5;color:var(--accent)} .b-fail{background:#f9e3df;color:var(--bad)}
  .toggle{display:inline-block;width:44px;height:24px;border-radius:999px;background:var(--ok);position:relative;vertical-align:middle}
  .toggle::after{content:"";position:absolute;right:3px;top:3px;width:18px;height:18px;border-radius:50%;background:#fff}
  .toggle.off{background:#d8cbb2}.toggle.off::after{right:auto;left:3px}
  .meter{height:12px;border-radius:999px;background:#efe6d3;overflow:hidden}
  .meter i{display:block;height:100%;background:var(--accent);width:25%}
  footer{max-width:1200px;margin:0 auto;padding:0 20px 40px;color:var(--muted);font-size:13px}
  a{color:var(--accent)}
</style>
</head>
<body>
<header>
  <div class="meta">Browser Agent SaaS · Wireframe v0.1 · 10 Dec 2026</div>
  <h1>Browser Agent — Key Screens</h1>
  <p class="sub">Low-fidelity layout reference. Warm light theme, mobile-first, 48px+ touch targets.
  Screens: Extension (S2–S5), Android (S6–S9), Dashboard (S11, S13). Layout spec: <a href="WIREFRAME.md">WIREFRAME.md</a> · Requirements: <a href="PRD.md">PRD.md</a> · Flows: <a href="DFD.md">DFD.md</a></p>
</header>

<main>
  <!-- S2 -->
  <section>
    <h2>S2 · Extension Sidepanel — Naya Goal</h2>
    <p class="desc">Goal likho, current site chip dekho, task start karo. Blocked domain par Start disabled + reason.</p>
    <div class="row">
      <div>
        <div class="panel">
          <div class="bar"><b>Browser Agent</b><span class="sp"></span><span class="chip">● Connected</span></div>
          <div class="body">
            <div class="label">Kya karwana hai?</div>
            <textarea placeholder="Example: Is form mein naam aur email bhar do, submit mat karna — pehle mujhse poochhna."></textarea>
            <div class="label">Site (current tab)</div>
            <span class="chip">🔒 example.com/form</span>
            <div style="height:12px"></div>
            <div class="btn primary">Start Task →</div>
            <div class="divider"></div>
            <div class="label">Pichhle tasks</div>
            <ul class="hist">
              <li><span>Form fill — example.com</span><span class="s-ok">✓ Done</span></li>
              <li><span>Price check — shop.com</span><span class="s-ok">✓ Done</span></li>
            </ul>
          </div>
        </div>
        <div class="cap">S2 · Idle / New Goal</div>
      </div>
    </div>
  </section>

  <!-- S3 -->
  <section>
    <h2>S3 · Extension Sidepanel — Running</h2>
    <p class="desc">Live status line, steps timeline, Takeover aur Stop hamesha haath mein. Sensitive upcoming step par lock icon.</p>
    <div class="row">
      <div>
        <div class="panel">
          <div class="bar"><span>← Task chal raha hai</span><span class="sp"></span><span class="btn small deny">■ Stop</span></div>
          <div class="body">
            <p class="status">Status: <b>Form bhar raha hai…</b></p>
            <p class="note">Site: example.com/form · Step 4 / 30</p>
            <ul class="steps">
              <li><span class="ic done">✓</span><span>Page khola</span></li>
              <li><span class="ic done">✓</span><span>Form mila</span></li>
              <li><span class="ic done">✓</span><span>Naam bhara</span></li>
              <li><span class="ic now">●</span><span>Email bhar raha hai…</span></li>
              <li><span class="ic lock">🔒</span><span>Submit — approval lagega</span></li>
            </ul>
            <div class="divider"></div>
            <div class="stack">
              <div class="btn ghost">👁 Khud Karo (Takeover)</div>
              <div class="btn deny">■ Stop Task</div>
            </div>
          </div>
        </div>
        <div class="cap">S3 · Running</div>
      </div>
    </div>
  </section>

  <!-- S4 -->
  <section>
    <h2>S4 · Approval — Extension Modal</h2>
    <p class="desc">Sensitive action se pehle preview: kya hoga, kis site par. 5 options — Once / Task / Site / Always / Deny. Jawab na mile to HOLD (kabhi auto-approve nahi).</p>
    <div class="row">
      <div>
        <div class="panel">
          <div class="bar"><b>⚠ Approval chahiye</b></div>
          <div class="body">
            <p class="status"><b>Action:</b> Form submit karna<br>
            <b>Site:</b> example.com<br>
            <span class="note">Detail: “Register” button dabega. Naam/email pehle se bhare hue hain.</span></p>
            <div class="stack">
              <div class="btn primary">✓ Haan, Karo (ek baar)</div>
              <div class="btn ghost">Is task ke liye allow</div>
              <div class="btn ghost">Is site ke liye allow</div>
              <div class="btn ghost">Hamesha allow</div>
              <div class="btn deny">✕ Nahi (Deny)</div>
            </div>
            <p class="note" style="margin-top:12px">Jawab na mile to action hold rahega — agent khud aage nahi badhega.</p>
          </div>
        </div>
        <div class="cap">S4 · Approval (payment / submit / send / delete)</div>
      </div>
    </div>
  </section>

  <!-- S5 -->
  <section>
    <h2>S5 · Summary — Success &amp; Fail</h2>
    <p class="desc">Khatm hone par saaf summary. Fail par bhi raasta: retry ya takeover — dead-end nahi.</p>
    <div class="row">
      <div>
        <div class="panel">
          <div class="bar"><b>✓ Task Complete</b></div>
          <div class="body">
            <div class="label">Kya hua</div>
            <ul class="steps">
              <li><span class="ic done">✓</span><span>Form bhar diya gaya</span></li>
              <li><span class="ic done">✓</span><span>Submit aapke approval se hua</span></li>
              <li><span class="ic done">✓</span><span>6 steps · ~40 second</span></li>
            </ul>
            <div class="stack">
              <div class="btn ghost">📋 Poori History Dekho</div>
              <div class="btn primary">➕ Naya Task</div>
            </div>
          </div>
        </div>
        <div class="cap">S5a · Success</div>
      </div>
      <div>
        <div class="panel">
          <div class="bar"><b style="color:var(--bad)">✕ Task Ruk Gaya</b></div>
          <div class="body">
            <p class="status">Reason: Page par button nahi mila (Step 5 par).</p>
            <div class="stack">
              <div class="btn primary">🔁 Dobara Try Karo</div>
              <div class="btn ghost">👁 Khud Karo</div>
            </div>
            <p class="note" style="margin-top:12px">Fail-fast: 2 DOM tries + 1 vision try ke baad takeover offer. Infinite loop nahi.</p>
          </div>
        </div>
        <div class="cap">S5b · Failed (with recovery)</div>
      </div>
    </div>
  </section>

  <!-- S6 + S7 -->
  <section>
    <h2>S6 + S7 · Android Browser — Home &amp; Running</h2>
    <p class="desc">Left: WebView browser + goal bar. Right: running state — status chip page ke upar, steps drawer neeche se swipe. Page hamesha dikhta rehta hai.</p>
    <div class="row">
      <div>
        <div class="phone">
          <div class="bar"><span>← →</span><span class="chip">🔒 example.com</span><span class="sp"></span><span>⋮</span></div>
          <div class="body">
            <div class="label">Agent ko bolo</div>
            <input type="text" placeholder="“Is form mein…” likho">
            <div style="height:10px"></div>
            <div class="btn primary">Start →</div>
          </div>
          <div class="webview">WebView page yahan render hoti hai.<br><br>Agent isi page ko DOM bridge se padhta hai aur touch events se chalata hai.<br><br>Login cookies isi WebView profile mein rehti hain — server par kabhi nahi jati.</div>
          <div class="bar" style="border-top:1px solid var(--line);border-bottom:none"><span>🏠 Home</span><span class="sp"></span><span>🕘 History</span><span class="sp"></span><span>⚙ Settings</span></div>
        </div>
        <div class="cap">S6 · Browser Home</div>
      </div>
      <div>
        <div class="phone">
          <div class="bar"><span>← →</span><span class="chip">🔒 example.com</span><span class="sp"></span><span>⋮</span></div>
          <div class="body" style="padding-bottom:0">
            <div style="border:1px solid var(--line);border-radius:12px;padding:12px;background:#fdfaf3">
              <p class="status" style="margin:0"><b>● Form bhar raha hai…</b> <span class="note">Step 4/30</span></p>
              <div style="height:10px"></div>
              <div class="row" style="gap:10px">
                <div class="btn ghost small" style="flex:1">👁 Takeover</div>
                <div class="btn deny small" style="flex:1">■ Stop</div>
              </div>
            </div>
          </div>
          <div class="webview">Page neeche dikhta rehta hai — agent jo click kare woh live nazar aata hai.</div>
          <div class="sheet">
            <div class="label" style="margin-top:0">≡ Steps (upar swipe karo)</div>
            <ul class="steps" style="margin-bottom:2px">
              <li><span class="ic done">✓</span><span>Page khola</span></li>
              <li><span class="ic now">●</span><span>Email bhar raha hai…</span></li>
            </ul>
          </div>
        </div>
        <div class="cap">S7 · Running (overlay + drawer)</div>
      </div>
    </div>
  </section>

  <!-- S8 -->
  <section>
    <h2>S8 · Android Approval Bottom Sheet</h2>
    <p class="desc">56px primary buttons, ek haath se decision. Bahar tap = hold (deny bhi nahi, auto-approve to bilkul nahi).</p>
    <div class="row">
      <div>
        <div class="phone">
          <div class="webview" style="min-height:120px">Page peeche dim ho jata hai jab sheet khulti hai.</div>
          <div class="sheet">
            <p class="status" style="margin-top:0"><b>⚠ Approval chahiye</b></p>
            <p>Form submit hoga — <span class="chip">🔒 example.com</span><br><span class="note">“Register” button dabega.</span></p>
            <div class="stack">
              <div class="btn primary" style="min-height:56px">✓ Haan, Karo</div>
              <div class="btn ghost">Is task ke liye allow</div>
              <div class="btn ghost">Is site ke liye allow</div>
              <div class="btn deny" style="min-height:56px">✕ Nahi</div>
            </div>
            <p class="note" style="margin-top:12px">Jawab na mile to hold rahega.</p>
          </div>
        </div>
        <div class="cap">S8 · Approval Bottom Sheet</div>
      </div>
    </div>
  </section>

  <!-- S11 -->
  <section>
    <h2>S11 · Web Dashboard — Sessions List</h2>
    <p class="desc">Desktop dashboard (max-w-7xl). Tenant-scoped list, status filters, client icon. Row click → S12 detail/replay.</p>
    <div class="row">
      <div class="desk">
        <div class="bar"><b>Browser Agent</b><span>Dashboard</span><span>History</span><span>Settings</span><span class="sp"></span><span class="btn small primary">+ Naya Task</span><span>👤</span></div>
        <div class="body">
          <div class="row" style="gap:8px">
            <span class="chip">All</span><span class="chip">✓ Done</span><span class="chip">● Running</span><span class="chip">✕ Failed</span><span class="chip">Mere tasks</span>
          </div>
          <div style="height:12px"></div>
          <table>
            <tr><th>Status</th><th>Goal</th><th>Site</th><th>Steps</th><th>Client</th><th>Date</th></tr>
            <tr><td><span class="badge b-ok">✓ Done</span></td><td>Form bhara</td><td>example.com</td><td>6</td><td>🧩</td><td>Aaj</td></tr>
            <tr><td><span class="badge b-run">● Running</span></td><td>Price check</td><td>shop.com</td><td>4/30</td><td>📱</td><td>Aaj</td></tr>
            <tr><td><span class="badge b-fail">✕ Failed</span></td><td>Booking adhoori</td><td>travel.com</td><td>12</td><td>🧩</td><td>Kal</td></tr>
          </table>
          <p class="note">Viewer role ke liye “+ Naya Task” nahi dikhta. Har row tenant-scoped hai.</p>
        </div>
      </div>
    </div>
    <div class="cap">S11 · Dashboard Sessions</div>
  </section>

  <!-- S12 + S13 -->
  <section>
    <h2>S12 · Session Replay &nbsp;·&nbsp; S13 · Settings</h2>
    <p class="desc">Left: ek task ki poori recording — timeline + step screenshots (Auditor core screen). Right: Admin controls — domain policy, approval defaults, devices, usage.</p>
    <div class="row">
      <div class="desk" style="flex:1 1 460px">
        <div class="bar"><span>← Sessions</span><b>Form fill — example.com</b><span class="sp"></span><span class="badge b-ok">✓ Done</span></div>
        <div class="body">
          <p class="note">Goal: “Is form mein details bhar do” · Client: Extension · 6 steps · ~40s</p>
          <div class="row">
            <div style="flex:1 1 200px">
              <ul class="steps">
                <li><span class="ic done">✓</span><span>1. Page khola</span></li>
                <li><span class="ic done">✓</span><span>2. Form mila</span></li>
                <li><span class="ic done">✓</span><span>3. Naam bhara</span></li>
                <li><span class="ic done">✓</span><span>4. Email bhara</span></li>
                <li><span class="ic done">✓</span><span>5. Approval diya</span></li>
                <li><span class="ic done">✓</span><span>6. Submit hua</span></li>
              </ul>
            </div>
            <div style="flex:1 1 220px;border:1px dashed var(--line);border-radius:12px;min-height:170px;display:grid;place-items:center;color:var(--muted);font-size:13px;text-align:center;padding:12px">
              Step ka screenshot<br><span class="note">(local file · signed token ≤15 min)</span>
            </div>
          </div>
        </div>
      </div>
      <div class="desk" style="flex:1 1 400px">
        <div class="bar"><b>Settings</b></div>
        <div class="body">
          <div class="label">Domain Policy</div>
          <p class="status" style="margin:0">Allowed: <span class="chip">example.com ✕</span><br>
          Blocked (default): <span class="chip">bank.com ✕</span> <span class="chip">medical.…</span></p>
          <div class="divider"></div>
          <div class="label">Approval Defaults</div>
          <p class="status">Payment par hamesha poochho <span class="toggle"></span><br>
          Submit par hamesha poochho <span class="toggle"></span><br>
          <span class="note">“Always allow” default OFF — on karne par warning dikhegi.</span></p>
          <div class="divider"></div>
          <div class="label">Connected Devices</div>
          <p class="status">🧩 Chrome Extension — <span class="s-ok" style="color:var(--ok);font-weight:600">Connected</span> &nbsp;<span class="btn small ghost">Disconnect</span><br>
          📱 Android App — <span style="color:var(--ok);font-weight:600">Connected</span> &nbsp;<span class="btn small ghost">Disconnect</span></p>
          <div class="divider"></div>
          <div class="label">Usage (is mahine)</div>
          <div class="meter"><i></i></div>
          <p class="note">Steps: 1,240 / 5,000 (25%) · 80% par warning banner har screen par.</p>
        </div>
      </div>
    </div>
  </section>
</main>

<footer>
  Related: <a href="PRD.md">PRD.md</a> · <a href="DFD.md">DFD.md</a> · <a href="WIREFRAME.md">WIREFRAME.md</a> · <a href="ARCHITECTURE.md">ARCHITECTURE.md</a> · <a href="RESEARCH.md">RESEARCH.md</a>
  — Layout spec upar wale docs mein hai; ye page sirf visual feel ke liye hai.
</footer>
</body>
</html>
```

---

# Appendix B: Decision Log

> Har bada decision yahan ek line mein — kab, kya decided, kyun. Build ke dauran badla to naya row add hoga, purana row nahi mitega.

| Date | Decision | Reason / Evidence |
|---|---|---|
| 10 Dec 2026 | Standalone project (`Desktop/Projects/browser-agent-saas/`), Twicy ke andar nahi | Product SaaS feature hai, alag repo |
| 10 Dec 2026 | Dono clients ek saath — Extension (MV3) + Android (Kotlin/WebView) | Ek hi backend brain, ek protocol |
| 10 Dec 2026 | Control: DOM/CDP primary + Vision fallback | Research: pure DOM fragile (shadow/canvas), pure vision costly |
| 10 Dec 2026 | Backend **Rust** (axum + tokio + sqlx + PostgreSQL) | Muse ka broker bhi Rust; spec-first flow; compile-time SQL |
| 10 Dec 2026 | Android mein AccessibilityService **nahi** | Play policy risk; own-WebView + CDP/DOM path |
| 10 Dec 2026 | Spec-first (rust-anything): SPEC + cases → owner approve → `spec check` green = done | Quality gate, no hallucinated done |
| 10 Dec 2026 | Passwords/OTP/card kabhi server/LLM ko nahi | Client-side redact (security invariant) |
| 10 Dec 2026 | Approval HOLD — koi auto-approve nahi | Sensitive actions user confirm karega |
| 10 Dec 2026 | REA teardown Part 7 mein lock: WASM pattern, screencast live preview, policy revision locking, per-command budgets | Evidence: Muse extension v2.1.75 (Part 7) |
| 10 Dec 2026 | Native host (`com.meta.muse.endo`) hamare design mein **nahi** hoga — extension seedha backend WS (JWT) | Host is machine par installed hi nahi; simpler, attestation concept security mein add hoga |

| 11 Dec 2026 | **Akshar = local vision engine (C1), TOON input / JSON output** | Owner decision — vision ke liye apna Rust OCR engine (laptop par backend ke saath; extension + APK dono screenshot backend ko bhejte hain); cloud VLM sirf C2 fallback. DOM LLM ko TOON mein, action strict JSON. Verified: tiled mode UI par 6/6 labels (Part 3 §10–11). |
| 11 Dec 2026 | **PERSONAL MODE v1** | Owner: "personal project, itna complex security kyun" — v1 single-user: SQLite (Postgres hata), static local token (JWT/tenant/signed-token hata), plans/billing/roles/multi-tenant `[SaaS-later]`. Rakha: redaction, approval gate, keys in .env/Keystore, step budget, local-only storage. Part 3 §7 rewrite. |
| 11 Dec 2026 | **Android STANDALONE (no LAN/laptop)** | Owner decision — phone par agent loop on-device (shared Rust `agent-core` ya Kotlin fallback), LLM seedha HTTPS, storage app-private, keys Keystore; phone C1 vision alag (Akshar port unverified, §12). |
| 11 Dec 2026 | **Docs audit: S3/presigned purge** | Local-first lock ke baad bacha hua S3 text PRD, Architecture, DFD (Level 0/1/2, D6, F0.7) aur Checklist se hataya; screenshots ab HTTP upload → local disk → authenticated endpoint. Muse REA re-audit Part 7 mein (numbers reproduce hue). |
| 11 Dec 2026 | **LLM Auto-Switcher & Multi-Provider Router** | Owner decision: "auto switcher system lagayenge... kuchh Inferway Qwen, kuchh NVIDIA NIM as per work and tokens". Multi-provider key pool (Inferway 1.5M free tier Qwen4-35B for fast/lightweight tasks + NVIDIA NIM 70B/72B for deep DOM/vision), with automatic 429 rate-limit fallback. |
| 10 Dec 2026 | **Storage Policy: 100% LOCAL-FIRST (ZERO CLOUD)** | Owner decision — "sab locally device par save hoga no cloud"; S3 cloud dependency removed. Screenshots, step logs, session audit sab local disk (`storage/` directory ya local filesystem) aur local PostgreSQL mein save honge. |
| 10 Dec 2026 | **LLM provider: NVIDIA NIM (OpenAI-compatible) + Continue-style customizable config** | Owner decision — "jaise tum chal rahe ho waisa hi"; base `https://integrate.api.nvidia.com/v1`, key `.env` se, DOM/vision models alag |
| 10 Dec 2026 | **Scope: fully universal** — koi fixed flow/site nahi; verify apni demo sites par | Owner decision — dynamic universal product |
| 10 Dec 2026 | Name/pricing/beta defaults: working title, pricing Phase 4 gate, beta = owner workspace pehle | Owner ne bola "socha nahi hai" — defaults lock kiye, Phase 4 par revisit |

**Ab koi pending product decision nahi hai** (Part 1 Section 1 sab tick). Baaki gate items sirf setup: `.env` values (NIM key) + owner doc review + adb/device (Phase 2).

---

# Appendix C: Changelog

| Version | Date | Kya badla |
|---|---|---|
| 0.1 | 10 Dec 2026 | Pehla draft — PRD, Architecture (NestJS pehle), Research, DFD, Wireframe ek file mein merge |
| 0.2 | 10 Dec 2026 | Backend stack Rust mein badla (axum/sqlx/tokio) — saare sections update |
| 0.3 | 10 Dec 2026 | Part 7 add — REA reverse-engineering Muse extension v2.1.75 (inventory, CDP methods, Noise tunnel, 26 endpoints) |
| 0.3.1 | 10 Dec 2026 | Part 7.6/7.7 add — WASM deep-dive (28 browsercore exports, 3 policy systems), native host search (`com.meta.muse.endo` not installed) |
| 0.3.2 | 10 Dec 2026 | Part 7.8 add — REA proper WASM inspection (WABT user-space), commandreport/decode exports, central blackhole confirm |
| 0.4 | 10 Dec 2026 | Part 7.10 add — system WABT retry (pacman), zstd REA complete, main-WASM exports taxonomy, native host final status |
| **1.0** | **10 Dec 2026** | **Frozen for Build** — numbering fix (7.1–7.9), git init + first commit, `.gitignore`, machine-verifiable gate YAML, REA lessons Part 3 mein integrate, Appendix B/C add, frontend YAML frontmatter |
| 2.0 | 12 Dec 2026 | **Build v0.1:** backend (Rust `agent-core` + daemon, 44 tests), extension (MV3, real-Chromium e2e), Android standalone (Kotlin engine mirror, ML Kit C1, 12 tests), CI workflow. Deviations: SQLite queries runtime-checked (not sqlx macros); screenshots over WS (base64) instead of separate HTTP upload; Android uses Kotlin fallback engine (no JNI) |
| 1.1 | 10 Dec 2026 | **Decisions locked:** LLM provider NVIDIA NIM (OpenAI-compatible, Continue-style config) · scope fully universal, verify demo sites par · name/pricing/beta defaults (Phase 4 par revisit) · `backend/.env.example` template add · Part 1 Section 1 + gate YAML update |

---

*End of documentation. Build tabhi shuru hoga jab Part 1 Final Gate green ho.*
