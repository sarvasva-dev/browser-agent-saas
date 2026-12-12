# android/ — Standalone Browser Agent app (Kotlin + WebView)

Phone par **standalone**: laptop/daemon/LAN ki zarurat nahi. Agent loop, LLM router, history, screenshots sab phone par;
internet sirf LLM API (Inferway / NVIDIA NIM / koi bhi OpenAI-compatible) ke liye.

```
app/src/main/java/dev/sarvasva/browseragent/
  core/        Protocol, Safety (TOON, redaction, policy, grants, loop guard), Prompt, LlmRouter, AgentEngine
               — backend/crates/agent-core ka Kotlin mirror (same prompts, same cases)
  browser/     WebViewDriver: DOM snapshot (assets/injected.js, extension wala hi script), real touch/key events,
               screenshot, ML Kit on-device OCR (C1 vision)
  data/        LocalStore (SQLite ledger + screenshots in filesDir), SecureSettings (Keystore-encrypted keys)
  MainActivity (S6–S9 browser + agent), SettingsActivity (S13), HistoryActivity (S10), AgentService (foreground)
```

## APK build

**GitHub Actions** (`.github/workflows/ci.yml`) har push par debug APK banata hai → Actions → run → artifact `browser-agent-debug-apk`.

**Local** (Android Studio ya SDK installed):
```bash
cd android
./gradlew assembleDebug            # app/build/outputs/apk/debug/app-debug.apk
./gradlew testDebugUnitTest        # core engine tests (JVM)
adb install -r app/build/outputs/apk/debug/app-debug.apk
```
Release signing (optional): `BA_KEYSTORE`, `BA_KEYSTORE_PASSWORD`, `BA_KEY_ALIAS`, `BA_KEY_PASSWORD` env set karke `./gradlew assembleRelease`.

## Pehli baar
1. App kholo → ⚙ Settings → NVIDIA key (`nvapi-…`) aur/ya Inferway key daalo (comma se multiple keys = key pool) → Save → "Test LLM connection".
2. Home par koi site kholo, upar goal likho → **Start**.
3. Submit/payment/send/delete par bottom sheet approval aayega. Bahar tap = hold (na approve, na deny).
4. Takeover / Stop chip mein, aur background mein notification se bhi.

`extension/src/injected.ts` badlo to: `cd extension && npm run build && cp dist/injected.js ../android/app/src/main/assets/` (CI check karta hai).
