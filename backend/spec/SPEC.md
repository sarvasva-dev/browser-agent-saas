# SPEC — browser-agent backend (Personal Mode v1)

Spec-first contract for `agent-core` + `browser-agent` daemon. Har case ek automated test hai;
`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` green = done.

## Input
- `.env` (see `.env.example`): `LOCAL_API_TOKEN` (required, ≥16 chars), LLM providers
  (`INFERWAY_*`, `NVIDIA_*`, `CUSTOM_*`), router/budget knobs, `AKSHAR_URL`.
- WebSocket `GET /ws?token=…` — JSON messages per `agent_core::protocol::{ClientMsg, ServerMsg}`.
- REST (Bearer token): `/v1/sessions`, `/v1/sessions/{id}`, `/v1/screenshots/{session}/{file}`,
  `/v1/settings/blocklist` (GET/PUT with `revision`), `/v1/grants` (GET/DELETE), `/v1/config`.
- Public: `/health`, `/` dashboard, `/demo/form`, `/demo/canvas`.

## Output
- `ServerMsg` stream: `observe.request` → `action` / `approval.request` / `user.question` →
  `session.status` / `step.log` → `session.done`.
- SQLite rows: `browser_sessions`, append-only `browser_steps`, `approval_grants`, `settings`.
- Screenshots: `LOCAL_STORAGE_DIR/{session}/{seq}.jpg` (local only).

## Bad input
- Wrong/missing token → 401 (WS upgrade refused).
- Unparseable WS message → `error` reply, connection stays open.
- Empty goal / no LLM configured → `error`, no session row.
- Model reply not JSON / unknown action / invented ref → fed back to the model, max 3 times, then FAILED.
- `navigate` to non-http(s) URL → rejected.

## Cases (tests)
| Case | Test |
|---|---|
| form-fill with SUBMIT approval, password never in prompt | `agent_loop::case_form_fill_with_approval` |
| deny → action not executed, model told | `case_approval_deny_does_not_act` |
| approval HOLD (no auto-approve), takeover ends it | `case_approval_hold_then_takeover`, `e2e::full_session_with_approval` |
| TASK/SITE grants, PAYMENT never persisted | `case_task_grant_skips_second_prompt_and_site_grant_persists`, `policy::payment_never_persisted` |
| max-steps stop | `case_max_steps_stop` |
| loop guard (same action 3×) → takeover | `case_loop_guard_takeover` |
| sensitive domain blocklist → no LLM call | `case_blocked_domain` |
| invented ref / DOM failure → deep tier | `case_invented_ref_and_dom_failures_escalate` |
| vision C1 local OCR (DPR scaled), no VLM call | `case_vision_c1_local_click_scaled_by_dpr` |
| vision C2 cloud | `case_vision_c2_cloud` |
| login/payment screenshot never to cloud | `case_sensitive_page_never_goes_to_cloud_vision` |
| ask_user round trip | `case_ask_user` |
| invalid JSON recovery | `case_invalid_json_recovers` |
| WS auth | `e2e::ws_requires_token` |
| reconnect + `session.attach` re-sends pending request | `e2e::takeover_stops_session_and_reattach_resends_pending` |
| blocklist optimistic lock (revision) | `e2e::blocklist_optimistic_lock` |
| redaction, TOON size, router env/tiers/cooldown | unit tests in `agent-core` |

## Out of scope (v1)
Multi-tenant, JWT, billing/plans, Postgres, cloud storage — `[SaaS-later]`.
