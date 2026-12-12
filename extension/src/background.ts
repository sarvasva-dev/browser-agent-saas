// MV3 service worker: WebSocket to the local daemon, session state machine,
// observe (DOM snapshot / screenshot) and act (CDP real input events).

import { Settings, UiState, PanelMsg, LogLine, DEFAULT_SETTINGS } from './types';

let settings: Settings = { ...DEFAULT_SETTINGS };
let ws: WebSocket | null = null;
let pingTimer: ReturnType<typeof setInterval> | undefined;
let reconnectTimer: ReturnType<typeof setTimeout> | undefined;
let reconnectDelay = 1000;
const ports = new Set<chrome.runtime.Port>();

const state: UiState = { conn: 'disconnected', session: null, history: [] };

// ---------------------------------------------------------------------------
// State broadcast + persistence (survives service-worker restarts)
// ---------------------------------------------------------------------------

function broadcast() {
  for (const p of ports) {
    try { p.postMessage({ type: 'state', state }); } catch { /* closed */ }
  }
  const s = state.session;
  const badge = !s ? '' : s.approval ? '!' : s.done ? '' : '●';
  chrome.action.setBadgeText({ text: badge }).catch(() => {});
  chrome.action.setBadgeBackgroundColor({ color: s?.approval ? '#f59e0b' : '#7c6cff' }).catch(() => {});
  chrome.storage.session.set({ baSession: s }).catch(() => {});
}

async function loadSettings() {
  const st = await chrome.storage.local.get('settings');
  settings = { ...DEFAULT_SETTINGS, ...(st.settings || {}) };
}

// ---------------------------------------------------------------------------
// WebSocket
// ---------------------------------------------------------------------------

function wsUrl() {
  const base = settings.daemonUrl.replace(/\/$/, '').replace(/^http/, 'ws');
  return `${base}/ws?token=${encodeURIComponent(settings.token)}`;
}

function send(msg: unknown) {
  if (ws?.readyState === WebSocket.OPEN) ws.send(JSON.stringify(msg));
}

async function connect() {
  if (!settings.token) {
    state.conn = 'disconnected';
    state.connError = 'Settings mein daemon token daalo.';
    return broadcast();
  }
  if (ws && (ws.readyState === WebSocket.OPEN || ws.readyState === WebSocket.CONNECTING)) return;
  clearTimeout(reconnectTimer);
  state.conn = 'connecting';
  state.connError = undefined;
  broadcast();
  // Probe /health first for a clearer error than a failed WS upgrade.
  try {
    const h = await fetch(settings.daemonUrl.replace(/\/$/, '') + '/health');
    const j = await h.json();
    state.health = j;
  } catch {
    state.conn = 'error';
    state.connError = `Daemon nahi mila (${settings.daemonUrl}). Terminal mein: cd backend && cargo run --release`;
    broadcast();
    scheduleReconnect();
    return;
  }
  const sock = new WebSocket(wsUrl());
  ws = sock;
  sock.onopen = () => {
    reconnectDelay = 1000;
    state.conn = 'connected';
    state.connError = undefined;
    broadcast();
    clearInterval(pingTimer);
    // WS traffic keeps the MV3 service worker alive (Chrome 116+).
    pingTimer = setInterval(() => send({ type: 'ping' }), 20_000);
    if (state.session && !state.session.done) send({ type: 'session.attach', sessionId: state.session.id });
    refreshHistory();
  };
  sock.onmessage = (ev) => {
    try { onServer(JSON.parse(ev.data)); } catch (e) { console.error('bad server msg', e); }
  };
  sock.onclose = (ev) => {
    if (ws !== sock) return;
    ws = null;
    clearInterval(pingTimer);
    const wasConnected = state.conn === 'connected';
    state.conn = 'error';
    state.connError = ev.code === 1006 && !wasConnected
      ? 'Connection refused — token galat ho sakta hai.'
      : 'Daemon se connection toota — dobara jod raha hai…';
    broadcast();
    scheduleReconnect();
  };
}

function scheduleReconnect() {
  clearTimeout(reconnectTimer);
  reconnectTimer = setTimeout(connect, reconnectDelay);
  reconnectDelay = Math.min(reconnectDelay * 2, 30_000);
}

async function refreshHistory() {
  try {
    const r = await fetch(settings.daemonUrl.replace(/\/$/, '') + '/v1/sessions?limit=8', {
      headers: { Authorization: 'Bearer ' + settings.token },
    });
    if (r.ok) {
      const j = await r.json();
      state.history = j.sessions.map((s: any) => ({
        id: s.id, goal: s.goal, status: s.status, siteHost: s.siteHost, createdAt: s.createdAt, summary: s.summary,
      }));
      broadcast();
    }
  } catch { /* ignore */ }
}

// ---------------------------------------------------------------------------
// Server messages
// ---------------------------------------------------------------------------

function log(seq: number, text: string, st: string) {
  const s = state.session;
  if (!s) return;
  const existing = s.logs.find((l: LogLine) => l.seq === seq && l.text === text);
  if (existing) existing.state = st;
  else s.logs.push({ seq, text, state: st });
  if (s.logs.length > 200) s.logs.splice(0, s.logs.length - 200);
}

async function onServer(m: any) {
  const s = state.session;
  if (m.sessionId && s && m.sessionId !== s.id && m.type !== 'session.created') return;
  switch (m.type) {
    case 'hello':
    case 'pong':
      return;
    case 'error':
      if (s && !s.id) { state.session = null; }
      state.lastError = m.message;
      broadcast();
      return;
    case 'session.created':
      if (!s || s.id) return;
      s.id = m.sessionId;
      s.maxSteps = m.maxSteps;
      broadcast();
      return;
    case 'session.status':
      if (!s) return;
      s.status = m.status;
      s.message = m.message;
      s.step = m.step;
      s.maxSteps = m.maxSteps;
      await overlay(true, m.message);
      broadcast();
      return;
    case 'step.log':
      log(m.seq, m.text, m.state);
      broadcast();
      return;
    case 'observe.request':
      return handleObserve(m);
    case 'action':
      return handleAction(m);
    case 'approval.request':
      if (!s) return;
      s.approval = { stepId: m.stepId, category: m.category, host: m.host, preview: m.preview };
      notify('Approval chahiye', `${m.category}: ${m.preview.split('\n')[0]}`);
      broadcast();
      return;
    case 'user.question':
      if (!s) return;
      s.question = { requestId: m.requestId, question: m.question };
      notify('Agent ka sawal', m.question);
      broadcast();
      return;
    case 'session.done':
      if (!s) return;
      s.done = { status: m.status, summary: m.summary, stepsUsed: m.stepsUsed, durationMs: m.durationMs };
      s.approval = undefined;
      s.question = undefined;
      await overlay(false);
      await detachDebugger();
      notify(m.status === 'DONE' ? 'Task complete ✓' : 'Task ruk gaya', m.summary);
      broadcast();
      refreshHistory();
      return;
  }
}

function notify(title: string, message: string) {
  if (!settings.notifications) return;
  try {
    chrome.notifications.create({ type: 'basic', iconUrl: 'icons/icon128.png', title, message: message.slice(0, 200) });
  } catch { /* ignore */ }
}

// ---------------------------------------------------------------------------
// Page access
// ---------------------------------------------------------------------------

function tabId(): number {
  const t = state.session?.tabId;
  if (t == null) throw new Error('no session tab');
  return t;
}

async function ensureInjected(tab: number) {
  await chrome.scripting.executeScript({ target: { tabId: tab }, files: ['injected.js'] });
}

async function call<T>(fn: (...a: any[]) => T, ...args: any[]): Promise<T> {
  const tab = tabId();
  await ensureInjected(tab);
  const [res] = await chrome.scripting.executeScript({ target: { tabId: tab }, func: fn as any, args });
  return res?.result as T;
}

async function overlay(show: boolean, text = '') {
  if (!settings.overlay || state.session?.tabId == null) return;
  try {
    await call((s: boolean, t: string) => (globalThis as any).__ba.setOverlay(s, t), show, text);
  } catch { /* restricted page */ }
}

async function waitForLoad(tab: number, timeoutMs = 15_000) {
  const t0 = Date.now();
  await sleep(300);
  while (Date.now() - t0 < timeoutMs) {
    const t = await chrome.tabs.get(tab);
    if (t.status === 'complete') return;
    await sleep(250);
  }
}

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

async function handleObserve(m: any) {
  const s = state.session;
  if (!s) return;
  const tab = s.tabId!;
  try {
    await waitForLoad(tab, 10_000);
    if (m.mode === 'dom') {
      const t = await chrome.tabs.get(tab);
      if (!t.url || /^(chrome|edge|about|chrome-extension|devtools):/.test(t.url) || t.url.startsWith('https://chrome.google.com/webstore')) {
        send({ type: 'observe.dom', sessionId: s.id, requestId: m.requestId,
          snapshot: { url: t.url || '', title: t.title || '', elements: [], text: '(browser internal page — scripts are not allowed here; navigate to a website)' } });
        return;
      }
      const snapshot = await call((o: any) => (globalThis as any).__ba.snapshot(o), { maxElements: 250, maxText: 3000 });
      send({ type: 'observe.dom', sessionId: s.id, requestId: m.requestId, snapshot });
    } else {
      const screenshot = await captureScreenshot(tab);
      send({ type: 'observe.vision', sessionId: s.id, requestId: m.requestId, screenshot });
    }
  } catch (e: any) {
    send({ type: 'observe.error', sessionId: s.id, requestId: m.requestId, message: String(e?.message || e) });
  }
}

async function captureScreenshot(tab: number) {
  const t = await chrome.tabs.get(tab);
  if (!t.active) await chrome.tabs.update(tab, { active: true });
  await call((v: boolean) => (globalThis as any).__ba.overlayVisible(v), false).catch(() => {});
  await sleep(80);
  let dataUrl: string;
  try {
    dataUrl = await chrome.tabs.captureVisibleTab(t.windowId, { format: 'jpeg', quality: 70 });
  } finally {
    await call((v: boolean) => (globalThis as any).__ba.overlayVisible(v), true).catch(() => {});
  }
  const cssWidth = await call(() => innerWidth);
  const bmp = await createImageBitmap(await (await fetch(dataUrl)).blob());
  const out = { dataBase64: dataUrl.split(',')[1], mime: 'image/jpeg', width: bmp.width, height: bmp.height, dpr: bmp.width / (cssWidth || bmp.width) };
  bmp.close();
  return out;
}

// ---------------------------------------------------------------------------
// CDP actor (real mouse / keyboard events)
// ---------------------------------------------------------------------------

let attachedTab: number | null = null;

async function attachDebugger(tab: number): Promise<boolean> {
  if (!settings.useCdp) return false;
  if (attachedTab === tab) return true;
  try {
    await chrome.debugger.attach({ tabId: tab }, '1.3');
    attachedTab = tab;
    return true;
  } catch (e: any) {
    if (String(e?.message).includes('Already attached')) { attachedTab = tab; return true; }
    console.warn('debugger attach failed, falling back to JS events', e);
    return false;
  }
}

async function detachDebugger() {
  if (attachedTab == null) return;
  const t = attachedTab;
  attachedTab = null;
  await chrome.debugger.detach({ tabId: t }).catch(() => {});
}

chrome.debugger.onDetach.addListener((src) => {
  if (src.tabId === attachedTab) attachedTab = null;
});

function cdp(tab: number, method: string, params?: object) {
  return chrome.debugger.sendCommand({ tabId: tab }, method, params);
}

async function mouseClick(tab: number, x: number, y: number) {
  await cdp(tab, 'Input.dispatchMouseEvent', { type: 'mouseMoved', x, y });
  await cdp(tab, 'Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button: 'left', clickCount: 1 });
  await sleep(40);
  await cdp(tab, 'Input.dispatchMouseEvent', { type: 'mouseReleased', x, y, button: 'left', clickCount: 1 });
}

const KEYS: Record<string, { code: string; key: string; vk: number; text?: string }> = {
  enter: { code: 'Enter', key: 'Enter', vk: 13, text: '\r' },
  tab: { code: 'Tab', key: 'Tab', vk: 9 },
  escape: { code: 'Escape', key: 'Escape', vk: 27 },
  backspace: { code: 'Backspace', key: 'Backspace', vk: 8 },
  arrowdown: { code: 'ArrowDown', key: 'ArrowDown', vk: 40 },
  arrowup: { code: 'ArrowUp', key: 'ArrowUp', vk: 38 },
  arrowleft: { code: 'ArrowLeft', key: 'ArrowLeft', vk: 37 },
  arrowright: { code: 'ArrowRight', key: 'ArrowRight', vk: 39 },
  space: { code: 'Space', key: ' ', vk: 32, text: ' ' },
  pagedown: { code: 'PageDown', key: 'PageDown', vk: 34 },
  pageup: { code: 'PageUp', key: 'PageUp', vk: 33 },
};

async function pressKey(tab: number, name: string, useCdp: boolean) {
  const k = KEYS[name.toLowerCase()] || { code: name, key: name, vk: 0 };
  if (useCdp) {
    await cdp(tab, 'Input.dispatchKeyEvent', { type: 'keyDown', key: k.key, code: k.code, windowsVirtualKeyCode: k.vk, text: k.text });
    await cdp(tab, 'Input.dispatchKeyEvent', { type: 'keyUp', key: k.key, code: k.code, windowsVirtualKeyCode: k.vk });
  } else {
    await call((key: string) => {
      const el = (document.activeElement || document.body) as HTMLElement;
      for (const t of ['keydown', 'keypress', 'keyup']) el.dispatchEvent(new KeyboardEvent(t, { key, bubbles: true, cancelable: true }));
      if (key === 'Enter') (el as HTMLInputElement).form?.requestSubmit?.();
    }, k.key);
  }
}

async function handleAction(m: any) {
  const s = state.session;
  if (!s) return;
  const tab = s.tabId!;
  const a = m.action;
  const t0 = Date.now();
  let ok = true;
  let detail: string | undefined;
  try {
    const before = (await chrome.tabs.get(tab)).url;
    const needsInput = ['CLICK', 'TYPE', 'VISION_CLICK', 'KEY'].includes(a.kind);
    const useCdp = needsInput ? await attachDebugger(tab) : false;
    switch (a.kind) {
      case 'CLICK': {
        const loc: any = await call((r: string) => (globalThis as any).__ba.locate(r), a.ref);
        if (!loc?.found) { ok = false; detail = 'element not found (page changed?)'; break; }
        if (useCdp && !loc.covered) await mouseClick(tab, loc.x, loc.y);
        else await call((r: string) => (globalThis as any).__ba.jsClick(r), a.ref);
        if (loc.covered) detail = 'element was covered by another element; used JS click';
        break;
      }
      case 'TYPE': {
        const loc: any = await call((r: string) => (globalThis as any).__ba.locate(r), a.ref);
        if (!loc?.found) { ok = false; detail = 'element not found'; break; }
        if (useCdp) {
          if (!loc.covered) await mouseClick(tab, loc.x, loc.y);
          await call((r: string) => (globalThis as any).__ba.focusSelect(r), a.ref);
          if (a.text) await cdp(tab, 'Input.insertText', { text: a.text });
          else await pressKey(tab, 'Backspace', true);
          const v = await call((r: string) => (globalThis as any).__ba.currentValue(r), a.ref);
          if (v !== null && a.text && !String(v).includes(a.text.slice(0, 20))) {
            // Some widgets swallow insertText — fall back to setter.
            await call((r: string, t: string) => (globalThis as any).__ba.setValue(r, t), a.ref, a.text);
          }
        } else {
          await call((r: string, t: string) => (globalThis as any).__ba.setValue(r, t), a.ref, a.text);
        }
        if (a.submit) await pressKey(tab, 'Enter', useCdp);
        break;
      }
      case 'SELECT': {
        const r: any = await call((ref: string, v: string) => (globalThis as any).__ba.selectOption(ref, v), a.ref, a.value);
        ok = !!r?.ok;
        detail = r?.detail;
        break;
      }
      case 'SCROLL': {
        const moved = await call((d: string, r?: string) => (globalThis as any).__ba.scroll(d, r), a.direction, a.ref ?? null);
        if (!moved) detail = 'page did not scroll (already at the end?)';
        break;
      }
      case 'NAVIGATE':
        await chrome.tabs.update(tab, { url: a.url });
        await waitForLoad(tab);
        break;
      case 'VISION_CLICK':
        if (useCdp) await mouseClick(tab, a.x, a.y);
        else await call((x: number, y: number) => (globalThis as any).__ba.clickAt(x, y), a.x, a.y);
        break;
      case 'KEY':
        await pressKey(tab, a.key, useCdp);
        break;
      case 'BACK':
        await chrome.tabs.goBack(tab).catch(() => { ok = false; detail = 'no history'; });
        await waitForLoad(tab);
        break;
      case 'WAIT':
        await sleep(Math.min(a.ms || 1500, 10_000));
        break;
      default:
        ok = false;
        detail = `unsupported action ${a.kind}`;
    }
    // Give SPA / navigation a moment to settle before the next observe.
    if (ok && ['CLICK', 'TYPE', 'VISION_CLICK', 'KEY'].includes(a.kind)) {
      await sleep(500);
      const after = await chrome.tabs.get(tab);
      if (after.status === 'loading' || after.url !== before) await waitForLoad(tab);
    }
  } catch (e: any) {
    ok = false;
    detail = String(e?.message || e);
  }
  send({ type: 'step.result', sessionId: s.id, stepId: m.stepId, ok, detail, latencyMs: Date.now() - t0 });
}

// ---------------------------------------------------------------------------
// Panel commands
// ---------------------------------------------------------------------------

async function startTask(goal: string) {
  if (state.conn !== 'connected') { await connect(); }
  if (state.conn !== 'connected') { state.lastError = state.connError || 'Daemon connected nahi hai.'; return broadcast(); }
  const [tab] = await chrome.tabs.query({ active: true, lastFocusedWindow: true });
  if (!tab?.id) { state.lastError = 'Koi active tab nahi mila.'; return broadcast(); }
  state.lastError = undefined;
  state.session = {
    id: '', goal, tabId: tab.id, status: 'RUNNING', message: 'Shuru kar raha hai…', step: 0,
    maxSteps: settings.maxSteps, logs: [], startedAt: Date.now(),
  };
  broadcast();
  send({ type: 'session.create', goal, client: 'EXTENSION', url: tab.url, maxSteps: settings.maxSteps, clientRef: String(Date.now()) });
}

async function endLocally(kind: 'takeover' | 'stop') {
  const s = state.session;
  if (!s) return;
  if (s.id && !s.done) send({ type: kind, sessionId: s.id });
  await overlay(false);
  await detachDebugger();
  if (!s.id) state.session = null;
  broadcast();
}

async function onPanel(msg: PanelMsg) {
  switch (msg.type) {
    case 'getState':
      broadcast();
      break;
    case 'connect':
      reconnectDelay = 1000;
      ws?.close();
      ws = null;
      await connect();
      break;
    case 'saveSettings':
      settings = { ...settings, ...msg.settings };
      await chrome.storage.local.set({ settings });
      ws?.close();
      ws = null;
      await connect();
      break;
    case 'start':
      await startTask(msg.goal);
      break;
    case 'stop':
      await endLocally('stop');
      break;
    case 'takeover':
      await endLocally('takeover');
      break;
    case 'approval': {
      const s = state.session;
      if (!s?.approval) break;
      send({ type: 'approval.reply', sessionId: s.id, stepId: s.approval.stepId, decision: msg.decision });
      s.approval = undefined;
      broadcast();
      break;
    }
    case 'answer': {
      const s = state.session;
      if (!s?.question) break;
      send({ type: 'user.reply', sessionId: s.id, requestId: s.question.requestId, text: msg.text });
      s.question = undefined;
      broadcast();
      break;
    }
    case 'clear':
      if (state.session?.done || !state.session?.id) state.session = null;
      state.lastError = undefined;
      broadcast();
      break;
    case 'openDashboard':
      chrome.tabs.create({ url: settings.daemonUrl.replace(/\/$/, '') + '/' });
      break;
    case 'refreshHistory':
      refreshHistory();
      break;
  }
}

chrome.runtime.onConnect.addListener((port) => {
  if (port.name !== 'sidepanel') return;
  ports.add(port);
  port.onMessage.addListener((m) => onPanel(m as PanelMsg));
  port.onDisconnect.addListener(() => ports.delete(port));
  port.postMessage({ type: 'state', state });
  port.postMessage({ type: 'settings', settings });
});

chrome.runtime.onMessage.addListener((m, sender) => {
  if (m?.type === 'page.takeover' && sender.tab?.id === state.session?.tabId && state.session && !state.session.done) {
    endLocally('takeover');
  }
});

// User closed the agent's tab -> stop.
chrome.tabs.onRemoved.addListener((id) => {
  if (state.session && state.session.tabId === id && !state.session.done) endLocally('stop');
});

chrome.runtime.onInstalled.addListener(() => {
  chrome.sidePanel.setPanelBehavior({ openPanelOnActionClick: true }).catch(() => {});
  chrome.contextMenus.create({ id: 'ba-ask', title: 'Browser Agent: is page par kaam karo…', contexts: ['page', 'selection'] }, () => void chrome.runtime.lastError);
});

chrome.contextMenus.onClicked.addListener(async (info, tab) => {
  if (info.menuItemId !== 'ba-ask' || !tab?.windowId) return;
  await chrome.sidePanel.open({ windowId: tab.windowId }).catch(() => {});
  if (info.selectionText) chrome.storage.session.set({ baPrefill: `Selected text: "${info.selectionText.slice(0, 500)}"\n` });
});

// Boot: restore settings + any running session, then connect.
(async () => {
  await loadSettings();
  chrome.sidePanel.setPanelBehavior({ openPanelOnActionClick: true }).catch(() => {});
  const st = await chrome.storage.session.get('baSession');
  if (st.baSession && st.baSession.id && !st.baSession.done) state.session = st.baSession;
  connect();
})();
