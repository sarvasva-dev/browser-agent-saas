import type { Decision, PanelMsg, Settings, UiState } from '../types';

const $ = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
const port = chrome.runtime.connect({ name: 'sidepanel' });
const send = (m: PanelMsg) => port.postMessage(m);

let state: UiState | null = null;
let settings: Settings | null = null;
let forceSettings = false;
let lastGoal = '';
let stepsFollow = true;

const ICON: Record<string, string> = { running: '●', done: '✓', failed: '✕', approval: '🔒', denied: '⛔', waiting: '?' };
const CAT: Record<string, string> = { PAYMENT: '💳 Payment karna', SUBMIT: '📨 Form submit karna', SEND: '✉ Message bhejna / post karna', DELETE: '🗑 Kuch delete karna' };
const DONE_TITLE: Record<string, string> = { DONE: '✓ Task complete', FAILED: '✕ Task ruk gaya', TAKEN_OVER: '👁 Aapne control le liya', STOPPED: '■ Task roka gaya' };

function esc(s: string) {
  return s.replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]!);
}
function ago(t: string) {
  const d = (Date.now() - new Date(t).getTime()) / 1000;
  if (d < 60) return 'abhi';
  if (d < 3600) return `${Math.floor(d / 60)}m`;
  if (d < 86400) return `${Math.floor(d / 3600)}h`;
  return new Date(t).toLocaleDateString();
}
function show(id: string) {
  for (const v of ['vSettings', 'vIdle', 'vRun']) $(v).classList.toggle('hidden', v !== id);
}

async function updateSite() {
  const [tab] = await chrome.tabs.query({ active: true, lastFocusedWindow: true });
  let host = '—';
  try { host = tab?.url ? new URL(tab.url).host || tab.url.split(':')[0] + ':' : '—'; } catch { /* */ }
  const chip = $('site');
  chip.textContent = host ? `Site: ${host}` : 'Site: —';
  chip.title = tab?.url || '';
  chip.classList.toggle('warn', !!tab?.url && /^(chrome|edge|about):/.test(tab.url));
}

function render() {
  if (!state || !settings) return;
  const s = state.session;

  const c = $('conn');
  c.className = 'conn ' + ({ connected: 'ok', connecting: 'wait', error: 'bad', disconnected: 'bad' } as const)[state.conn];
  c.textContent = state.conn === 'connected' ? '● Live' : state.conn === 'connecting' ? '● …' : '● Offline';
  c.title = state.connError || '';

  const banner = $('banner');
  const msg = state.lastError || (state.conn !== 'connected' ? state.connError : '') ||
    (state.conn === 'connected' && state.health && !state.health.llmConfigured
      ? 'Daemon chal raha hai par koi LLM key nahi — backend/.env mein NVIDIA_API_KEY / INFERWAY_API_KEY daalo.' : '');
  banner.textContent = msg || '';
  banner.className = 'banner' + (msg ? '' : ' hidden') + (state.conn === 'connecting' ? ' info' : '');

  if (forceSettings || !settings.token) {
    show('vSettings');
  } else if (s) {
    show('vRun');
    renderRun();
  } else {
    show('vIdle');
    renderIdle();
  }
  renderApproval();
}

function renderIdle() {
  const g = $<HTMLTextAreaElement>('goal');
  $<HTMLButtonElement>('btnStart').disabled = !g.value.trim() || state!.conn !== 'connected';
  const h = $('history');
  h.innerHTML = state!.history.length
    ? state!.history.slice(0, 6).map((x) => `<li data-goal="${esc(x.goal)}" title="${esc(x.summary || '')}">
        <div class="t"><span class="st-${esc(x.status)}">${x.status === 'DONE' ? '✓' : x.status === 'FAILED' ? '✕' : '•'}</span> ${esc(x.goal)}</div>
        <div class="muted small">${esc(x.siteHost || '—')} · ${ago(x.createdAt)}</div></li>`).join('')
    : '<li class="muted small" style="cursor:default">Abhi tak koi task nahi.</li>';
  h.querySelectorAll<HTMLLIElement>('li[data-goal]').forEach((li) => (li.onclick = () => {
    g.value = li.dataset.goal || '';
    renderIdle();
    g.focus();
  }));
}

function renderRun() {
  const s = state!.session!;
  $('rGoal').textContent = s.goal;
  $('rStatus').textContent = s.done ? (DONE_TITLE[s.done.status] || s.done.status) : s.message || '…';
  $('rStep').textContent = `Step ${s.step} / ${s.maxSteps}`;
  $('rBar').style.width = `${Math.min(100, (s.step / Math.max(1, s.maxSteps)) * 100)}%`;
  document.querySelector<HTMLElement>('.pulse')!.style.visibility = s.done ? 'hidden' : 'visible';
  chrome.tabs.get(s.tabId!).then((t) => {
    try { $('rSite').textContent = new URL(t.url || '').host; } catch { $('rSite').textContent = ''; }
  }).catch(() => ($('rSite').textContent = ''));

  const steps = $('steps');
  // Collapse duplicate log lines per seq: keep the latest state per (seq,text).
  steps.innerHTML = s.logs.map((l) => `<li class="${esc(l.state)}"><span class="i">${ICON[l.state] || '•'}</span><span>${l.seq}. ${esc(l.text)}</span></li>`).join('')
    || '<li class="muted"><span class="i">●</span><span>Page dekh raha hai…</span></li>';
  if (stepsFollow) steps.lastElementChild?.scrollIntoView({ block: 'nearest' });

  const q = $('question');
  q.classList.toggle('hidden', !s.question);
  if (s.question) $('qText').textContent = s.question.question;

  const done = $('done');
  done.classList.toggle('hidden', !s.done);
  $('runBtns').classList.toggle('hidden', !!s.done);
  if (s.done) {
    $('dTitle').textContent = DONE_TITLE[s.done.status] || s.done.status;
    $('dTitle').className = 'st-' + s.done.status;
    $('dSummary').textContent = s.done.summary;
    $('dStats').textContent = `${s.done.stepsUsed} steps · ~${Math.round(s.done.durationMs / 1000)} sec`;
    $('btnRetry').classList.toggle('hidden', s.done.status === 'DONE');
  }
}

function renderApproval() {
  const a = state?.session?.approval;
  $('approval').classList.toggle('hidden', !a);
  if (!a) return;
  $('aCat').textContent = CAT[a.category] || a.category;
  $('aHost').textContent = a.host;
  $('aPreview').textContent = a.preview;
  // Money always needs a fresh decision per task.
  $('aSite').classList.toggle('hidden', a.category === 'PAYMENT');
  $('aAlways').classList.toggle('hidden', a.category === 'PAYMENT');
}

function fillSettings() {
  if (!settings) return;
  $<HTMLInputElement>('sUrl').value = settings.daemonUrl;
  $<HTMLInputElement>('sToken').value = settings.token;
  $<HTMLInputElement>('sMax').value = String(settings.maxSteps);
  $<HTMLInputElement>('sCdp').checked = settings.useCdp;
  $<HTMLInputElement>('sOverlay').checked = settings.overlay;
  $<HTMLInputElement>('sNotif').checked = settings.notifications;
}

port.onMessage.addListener((m: any) => {
  if (m.type === 'state') state = m.state;
  if (m.type === 'settings') { settings = m.settings; fillSettings(); }
  render();
});

// ---- events ----
$('btnSettings').onclick = () => { forceSettings = !forceSettings; fillSettings(); render(); };
$('btnSave').onclick = () => {
  const s: Partial<Settings> = {
    daemonUrl: $<HTMLInputElement>('sUrl').value.trim() || 'http://127.0.0.1:8787',
    token: $<HTMLInputElement>('sToken').value.trim(),
    maxSteps: Math.max(1, Math.min(100, parseInt($<HTMLInputElement>('sMax').value, 10) || 30)),
    useCdp: $<HTMLInputElement>('sCdp').checked,
    overlay: $<HTMLInputElement>('sOverlay').checked,
    notifications: $<HTMLInputElement>('sNotif').checked,
  };
  if (!s.token) { $('sMsg').textContent = 'Token zaroori hai.'; return; }
  settings = { ...settings!, ...s };
  send({ type: 'saveSettings', settings: s });
  $('sMsg').textContent = 'Saved — connect kar raha hai…';
  forceSettings = false;
  render();
};
$('btnDash').onclick = () => send({ type: 'openDashboard' });

const goal = $<HTMLTextAreaElement>('goal');
goal.oninput = () => renderIdle();
goal.onkeydown = (e) => {
  if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) $('btnStart').click();
};
$('btnStart').onclick = () => {
  const g = goal.value.trim();
  if (!g) return;
  lastGoal = g;
  stepsFollow = true;
  send({ type: 'start', goal: g });
  goal.value = '';
};
document.querySelectorAll<HTMLButtonElement>('#suggest button').forEach((b) => (b.onclick = () => {
  goal.value = b.dataset.g || '';
  renderIdle();
  goal.focus();
}));

$('btnStop').onclick = () => send({ type: 'stop' });
$('btnTakeover').onclick = () => send({ type: 'takeover' });
$('btnNew').onclick = () => send({ type: 'clear' });
$('btnRetry').onclick = () => {
  const g = state?.session?.goal || lastGoal;
  send({ type: 'clear' });
  if (g) setTimeout(() => send({ type: 'start', goal: g }), 50);
};
$('btnHist').onclick = () => send({ type: 'openDashboard' });
$('steps').addEventListener('scroll', () => { stepsFollow = false; });

document.querySelectorAll<HTMLButtonElement>('#approval button[data-d]').forEach((b) => (b.onclick = () => {
  send({ type: 'approval', decision: b.dataset.d as Decision });
}));
// Clicking outside the sheet = HOLD (neither approve nor deny).

const qInput = $<HTMLInputElement>('qInput');
$('qSend').onclick = () => {
  const t = qInput.value.trim();
  if (!t) return;
  send({ type: 'answer', text: t });
  qInput.value = '';
};
qInput.onkeydown = (e) => { if (e.key === 'Enter') $('qSend').click(); };

chrome.tabs.onActivated.addListener(updateSite);
chrome.tabs.onUpdated.addListener((_id, info) => { if (info.url || info.status === 'complete') updateSite(); });
updateSite();
chrome.storage.session.get('baPrefill').then((r) => {
  if (r.baPrefill) { goal.value = r.baPrefill; chrome.storage.session.remove('baPrefill'); renderIdle(); }
});
send({ type: 'getState' });
send({ type: 'refreshHistory' });
