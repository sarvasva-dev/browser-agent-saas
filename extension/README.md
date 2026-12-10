# extension/

Chrome/Edge MV3 extension (TypeScript) — Phase 1 mein scaffold hoga.

Planned structure:
- `manifest.json` — MV3, permissions: tabs, scripting, debugger, storage, sidePanel
- `src/background.ts` — service worker, backend WebSocket, session state machine
- `src/content.ts` — DOM snapshot extractor + element ref tagging
- `src/sidepanel/` — goal input, live steps, Approve/Deny, Takeover
- `src/actor.ts` — ref → click/type/select (CDP real events)

Design details: `../docs/BROWSER_AGENT_COMPLETE.md` dekho (Part 3 Architecture).
