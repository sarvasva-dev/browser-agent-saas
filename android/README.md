# android/

Android Native app (Kotlin + WebView) — **STANDALONE**: laptop/LAN/backend par koi dependency nahi. Phase 2 mein scaffold hoga.

Planned structure:
- `MainActivity.kt` — WebView host, address bar, tabs
- `BrowserViewModel.kt` — session state, step streaming
- `DomBridge.kt` — JS injection se DOM snapshot + ref tagging
- `VisionCapture.kt` — WebView bitmap screenshot
- `AgentEngine.kt` — on-device agent loop (Rust `agent-core` via JNI/UniFFI, ya Kotlin fallback)
- `LlmClient.kt` — seedha HTTPS → NIM / Inferway, key pool + failover
- `LocalStore.kt` — app-private SQLite + filesDir
- `ApprovalSheet.kt` — action preview + Allow/Deny bottom sheet

Keys app Settings se, Android Keystore-backed storage mein. Design: `../docs/BROWSER_AGENT_COMPLETE.md` (Part 3 §5, §11, §12).
