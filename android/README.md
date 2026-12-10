# android/

Android Native app (Kotlin + WebView) — Phase 2 mein scaffold hoga.

Planned structure:
- `MainActivity.kt` — WebView host, address bar, tabs
- `BrowserViewModel.kt` — session state, step streaming
- `DomBridge.kt` — JS injection se DOM snapshot + ref tagging
- `VisionCapture.kt` — WebView bitmap screenshot
- `AgentClient.kt` — OkHttp WebSocket client → backend gateway
- `ApprovalSheet.kt` — action preview + Allow/Deny bottom sheet

Design details: `../docs/BROWSER_AGENT_COMPLETE.md` dekho (Part 3 Architecture).
