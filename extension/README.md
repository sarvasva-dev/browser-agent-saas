# extension/ — Chrome/Edge MV3 (TypeScript)

```
public/manifest.json      MV3: tabs, scripting, debugger, storage, sidePanel, notifications, contextMenus
src/background.ts         service worker: daemon WebSocket (reconnect + session.attach), observe/act, CDP actor
src/injected.ts           page script: DOM snapshot + stable refs, in-page redaction, locate/scroll/select, overlay (Esc = takeover)
src/sidepanel/            S1 connect · S2 goal · S3 running · S4 approval · S5 done (Hinglish UI)
e2e/                      real Chromium + daemon + fake LLM end-to-end test
```

```bash
npm ci
npm run build        # → dist/ (Load unpacked)
npm run watch        # dev
npm run typecheck
```

- Clicks/typing `chrome.debugger` (CDP `Input.dispatchMouseEvent` / `Input.insertText`) se real events hain; Chrome upar "is debugging this browser" bar dikhata hai — Settings mein CDP band karke JS events par chala sakte ho.
- Agent sirf us tab par kaam karta hai jahan task start hua; tab band = task stop.
- Right-click → "Browser Agent: is page par kaam karo…" se selected text goal mein aa jata hai.
