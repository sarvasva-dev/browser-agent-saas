// Injected into the page (extension isolated world) via chrome.scripting.
// Installs `globalThis.__ba` with DOM snapshot + ref resolution helpers.
// Secrets (password / OTP / card fields) are redacted HERE, before anything
// leaves the page (Part 3 §7 rule 1).

type Bbox = [number, number, number, number];

interface El {
  ref: string;
  role: string;
  name: string;
  tag: string;
  inputType?: string;
  value?: string;
  placeholder?: string;
  href?: string;
  checked: boolean;
  disabled: boolean;
  inView: boolean;
  bbox: Bbox;
  options?: string[];
}

declare global {
  // eslint-disable-next-line no-var
  var __ba: any;
}

(() => {
  if (globalThis.__ba?.version === 3) return;

  const REF_ATTR = 'data-ba-ref';
  let seq = (globalThis.__ba?.seq as number) || 0;

  const INTERACTIVE =
    'a[href],button,input:not([type=hidden]),select,textarea,summary,[contenteditable=""],[contenteditable="true"],' +
    '[role=button],[role=link],[role=checkbox],[role=radio],[role=tab],[role=menuitem],[role=option],[role=switch],' +
    '[role=combobox],[role=textbox],[role=searchbox],[role=slider],[role=spinbutton],[role=treeitem],[onclick],[tabindex]:not([tabindex="-1"])';

  const SECRET_NAME = /pass(word|code)?|\bpin\b|otp|one[- ]?time|cvv|cvc|security code|card ?number|\bssn\b|aadhaar|secret|api[ _-]?key/i;
  const SECRET_AUTOCOMPLETE = /one-time-code|cc-number|cc-csc|cc-exp|current-password|new-password/;

  function visible(el: Element, r: DOMRect): boolean {
    if (r.width < 2 || r.height < 2) return false;
    const s = getComputedStyle(el);
    return s.visibility !== 'hidden' && s.display !== 'none' && parseFloat(s.opacity || '1') > 0.05;
  }

  function implicitRole(el: Element): string {
    const tag = el.tagName.toLowerCase();
    const explicit = el.getAttribute('role');
    if (explicit) return explicit.split(' ')[0];
    if (tag === 'a') return 'link';
    if (tag === 'button' || tag === 'summary') return 'button';
    if (tag === 'select') return 'combobox';
    if (tag === 'textarea') return 'textbox';
    if (tag === 'input') {
      const t = ((el as HTMLInputElement).type || 'text').toLowerCase();
      if (['button', 'submit', 'reset', 'image'].includes(t)) return 'button';
      if (t === 'checkbox') return 'checkbox';
      if (t === 'radio') return 'radio';
      if (t === 'range') return 'slider';
      if (t === 'search') return 'searchbox';
      return 'textbox';
    }
    if ((el as HTMLElement).isContentEditable) return 'textbox';
    return 'generic';
  }

  function clean(s: string | null | undefined, max = 100): string {
    const t = (s || '').replace(/\s+/g, ' ').trim();
    return t.length > max ? t.slice(0, max - 1) + '…' : t;
  }

  function accName(el: Element): string {
    const he = el as HTMLElement;
    const aria = el.getAttribute('aria-label');
    if (aria) return clean(aria);
    const lb = el.getAttribute('aria-labelledby');
    if (lb) {
      const t = lb.split(/\s+/).map((id) => el.ownerDocument.getElementById(id)?.textContent || '').join(' ');
      if (t.trim()) return clean(t);
    }
    const id = el.getAttribute('id');
    if (id && /^(input|select|textarea)$/i.test(el.tagName)) {
      try {
        const l = el.ownerDocument.querySelector(`label[for="${CSS.escape(id)}"]`);
        if (l?.textContent?.trim()) return clean(l.textContent);
      } catch { /* ignore */ }
    }
    const wrap = el.closest('label');
    if (wrap && wrap !== el && wrap.textContent?.trim()) return clean(wrap.textContent);
    if (el.tagName === 'INPUT') {
      const t = (el as HTMLInputElement).type;
      if (['button', 'submit', 'reset'].includes(t)) return clean((el as HTMLInputElement).value || t);
      if (t === 'image') return clean(el.getAttribute('alt') || 'submit');
    }
    const img = el.querySelector?.('img[alt]');
    const txt = clean(he.innerText || el.textContent || '', 100);
    if (txt) return txt;
    if (img) return clean(img.getAttribute('alt'));
    return clean(el.getAttribute('title') || el.getAttribute('name') || '');
  }

  function isSecret(el: Element, name: string): boolean {
    if (el.tagName !== 'INPUT' && el.tagName !== 'TEXTAREA') return false;
    const i = el as HTMLInputElement;
    if ((i.type || '').toLowerCase() === 'password') return true;
    const ac = (i.getAttribute('autocomplete') || '').toLowerCase();
    if (SECRET_AUTOCOMPLETE.test(ac)) return true;
    return SECRET_NAME.test(`${name} ${i.name} ${i.id} ${i.placeholder}`);
  }

  function refOf(el: Element): string {
    let r = el.getAttribute(REF_ATTR);
    if (!r) {
      r = 'e' + ++seq;
      el.setAttribute(REF_ATTR, r);
      if (globalThis.__ba) globalThis.__ba.seq = seq;
    }
    return r;
  }

  /** All roots: document, open shadow roots, same-origin iframes (with offsets). */
  function* roots(doc: Document | ShadowRoot, ox = 0, oy = 0): Generator<[Document | ShadowRoot, number, number]> {
    yield [doc, ox, oy];
    const all = doc.querySelectorAll('*');
    for (const el of all) {
      if ((el as HTMLElement).shadowRoot) yield* roots((el as HTMLElement).shadowRoot!, ox, oy);
      if (el.tagName === 'IFRAME') {
        try {
          const f = el as HTMLIFrameElement;
          const d = f.contentDocument;
          if (d) {
            const r = f.getBoundingClientRect();
            yield* roots(d, ox + r.left, oy + r.top);
          }
        } catch { /* cross-origin */ }
      }
    }
  }

  function find(ref: string): { el: Element; ox: number; oy: number } | null {
    for (const [root, ox, oy] of roots(document)) {
      const el = root.querySelector(`[${REF_ATTR}="${ref}"]`);
      if (el) return { el, ox, oy };
    }
    return null;
  }

  function snapshot(opts: { maxElements?: number; maxText?: number } = {}) {
    const maxEls = opts.maxElements ?? 250;
    const vw = innerWidth, vh = innerHeight;
    const out: El[] = [];
    let sensitive = false;
    const seen = new Set<Element>();
    for (const [root, ox, oy] of roots(document)) {
      for (const el of root.querySelectorAll(INTERACTIVE)) {
        if (seen.has(el)) continue;
        seen.add(el);
        const r = el.getBoundingClientRect();
        if (!visible(el, r)) continue;
        const x = r.left + ox, y = r.top + oy;
        const inView = x + r.width > 0 && y + r.height > 0 && x < vw && y < vh;
        // Skip far-away elements (> 3 viewports below) to save tokens.
        if (y > vh * 4 || y + r.height < -vh * 2) continue;
        const name = accName(el);
        const tag = el.tagName.toLowerCase();
        const e: El = {
          ref: refOf(el),
          role: implicitRole(el),
          name,
          tag,
          checked: !!(el as HTMLInputElement).checked || el.getAttribute('aria-checked') === 'true',
          disabled: !!(el as HTMLButtonElement).disabled || el.getAttribute('aria-disabled') === 'true',
          inView,
          bbox: [Math.round(x), Math.round(y), Math.round(r.width), Math.round(r.height)],
        };
        if (tag === 'input') e.inputType = ((el as HTMLInputElement).type || 'text').toLowerCase();
        const ph = el.getAttribute('placeholder');
        if (ph) e.placeholder = clean(ph, 60);
        if (tag === 'a') {
          const h = (el as HTMLAnchorElement).href;
          if (h && !h.startsWith('javascript:')) e.href = h.length > 120 ? h.slice(0, 120) : h;
        }
        if (tag === 'select') {
          const s = el as HTMLSelectElement;
          e.options = Array.from(s.options).slice(0, 30).map((o) => clean(o.text, 40));
          e.value = clean(s.selectedOptions[0]?.text || '', 60);
        } else if (tag === 'input' || tag === 'textarea') {
          const v = (el as HTMLInputElement).value;
          if (isSecret(el, name)) {
            sensitive = true;
            if (v) e.value = (el as HTMLInputElement).type === 'password' ? '[REDACTED:password]' : '[REDACTED:secret]';
          } else if (v && !['button', 'submit', 'reset', 'checkbox', 'radio'].includes(e.inputType || '')) {
            e.value = clean(v, 80);
          }
        } else if ((el as HTMLElement).isContentEditable) {
          e.value = clean((el as HTMLElement).innerText, 80);
        }
        out.push(e);
      }
    }
    // In-view first, then the rest, capped.
    out.sort((a, b) => Number(b.inView) - Number(a.inView));
    const text = clean(document.body?.innerText || '', opts.maxText ?? 3000);
    return {
      url: location.href,
      title: document.title,
      viewport: { width: vw, height: vh, dpr: devicePixelRatio || 1, scrollY: Math.round(scrollY), scrollHeight: document.documentElement.scrollHeight },
      elements: out.slice(0, maxEls),
      text: text.replace(/\b\d(?:[ -]?\d){12,18}\b/g, '[REDACTED:number]'),
      sensitivePage: sensitive,
    };
  }

  /** Scroll element into view, return its centre in top-level viewport CSS px. */
  function locate(ref: string) {
    const f = find(ref);
    if (!f) return { found: false };
    const el = f.el as HTMLElement;
    el.scrollIntoView({ block: 'center', inline: 'center', behavior: 'instant' as ScrollBehavior });
    const r = el.getBoundingClientRect();
    // Recompute iframe offset after scrolling.
    let ox = 0, oy = 0;
    let w: Window | null = el.ownerDocument.defaultView;
    while (w && w !== window && w.frameElement) {
      const fr = w.frameElement.getBoundingClientRect();
      ox += fr.left; oy += fr.top;
      w = w.parent;
    }
    const x = r.left + ox + r.width / 2, y = r.top + oy + r.height / 2;
    // Is something covering it?
    const top = document.elementFromPoint(x, y);
    const covered = !!top && top !== el && !el.contains(top) && !top.contains(el) && el.ownerDocument === document;
    return { found: true, x, y, w: r.width, h: r.height, covered, tag: el.tagName.toLowerCase() };
  }

  function focusSelect(ref: string) {
    const f = find(ref);
    if (!f) return false;
    const el = f.el as HTMLInputElement;
    el.focus();
    if ((el as HTMLElement).isContentEditable) {
      const range = document.createRange();
      range.selectNodeContents(el);
      const sel = getSelection();
      sel?.removeAllRanges();
      sel?.addRange(range);
    } else if (typeof el.select === 'function') {
      try { el.select(); } catch { /* number inputs */ }
    }
    return true;
  }

  /** Fallback typing without CDP: native setter + input/change events. */
  function setValue(ref: string, text: string) {
    const f = find(ref);
    if (!f) return false;
    const el = f.el as HTMLInputElement;
    el.focus();
    if ((el as HTMLElement).isContentEditable) {
      el.textContent = text;
    } else {
      const proto = el.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
      Object.getOwnPropertyDescriptor(proto, 'value')?.set?.call(el, text);
    }
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
    return true;
  }

  function currentValue(ref: string): string | null {
    const f = find(ref);
    if (!f) return null;
    const el = f.el as HTMLInputElement;
    return (el as HTMLElement).isContentEditable ? (el as HTMLElement).innerText : el.value ?? null;
  }

  function selectOption(ref: string, value: string) {
    const f = find(ref);
    if (!f) return { ok: false, detail: 'element not found' };
    const el = f.el as HTMLSelectElement;
    if (el.tagName !== 'SELECT') return { ok: false, detail: 'not a <select>; click it and pick the option instead' };
    const want = value.trim().toLowerCase();
    const opt = Array.from(el.options).find((o) => o.text.trim().toLowerCase() === want || o.value.toLowerCase() === want)
      || Array.from(el.options).find((o) => o.text.toLowerCase().includes(want));
    if (!opt) return { ok: false, detail: `option "${value}" not found` };
    el.value = opt.value;
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
    return { ok: true, detail: `selected "${opt.text.trim()}"` };
  }

  function jsClick(ref: string) {
    const f = find(ref);
    if (!f) return false;
    const el = f.el as HTMLElement;
    el.scrollIntoView({ block: 'center' });
    for (const t of ['pointerdown', 'mousedown', 'pointerup', 'mouseup']) {
      el.dispatchEvent(new MouseEvent(t, { bubbles: true, cancelable: true, view: window }));
    }
    el.click();
    return true;
  }

  function clickAt(x: number, y: number) {
    const el = document.elementFromPoint(x, y) as HTMLElement | null;
    if (!el) return false;
    for (const t of ['pointerdown', 'mousedown', 'pointerup', 'mouseup', 'click']) {
      el.dispatchEvent(new MouseEvent(t, { bubbles: true, cancelable: true, clientX: x, clientY: y, view: window }));
    }
    return true;
  }

  function scroll(direction: 'up' | 'down', ref?: string) {
    const amount = Math.round(innerHeight * 0.8) * (direction === 'up' ? -1 : 1);
    if (ref) {
      const f = find(ref);
      if (f) {
        (f.el as HTMLElement).scrollBy({ top: amount, behavior: 'instant' as ScrollBehavior });
        return true;
      }
    }
    const before = scrollY;
    scrollBy({ top: amount, behavior: 'instant' as ScrollBehavior });
    return scrollY !== before;
  }

  // ---- visual overlay while the agent is driving (Esc = takeover) ----
  let overlay: HTMLDivElement | null = null;
  function onKey(e: KeyboardEvent) {
    if (e.key === 'Escape' && overlay) chrome.runtime.sendMessage({ type: 'page.takeover' }).catch(() => {});
  }
  function setOverlay(show: boolean, text = '') {
    if (!show) {
      overlay?.remove();
      overlay = null;
      removeEventListener('keydown', onKey, true);
      return;
    }
    if (!overlay) {
      overlay = document.createElement('div');
      overlay.setAttribute('data-ba-overlay', '1');
      const sh = overlay.attachShadow({ mode: 'open' });
      sh.innerHTML = `<style>
        .glow{position:fixed;inset:0;pointer-events:none;z-index:2147483646;box-shadow:inset 0 0 0 3px #7c6cff, inset 0 0 28px 6px rgba(124,108,255,.45);border-radius:4px;animation:p 2s ease-in-out infinite}
        @keyframes p{50%{box-shadow:inset 0 0 0 3px #a78bfa, inset 0 0 40px 10px rgba(124,108,255,.3)}}
        .bar{position:fixed;left:50%;bottom:18px;transform:translateX(-50%);z-index:2147483647;display:flex;gap:10px;align-items:center;
          background:#151821;color:#fff;font:13px system-ui,sans-serif;padding:8px 10px 8px 14px;border-radius:999px;box-shadow:0 6px 24px rgba(0,0,0,.35);max-width:80vw}
        .dot{width:8px;height:8px;border-radius:50%;background:#a78bfa;animation:b 1s infinite}@keyframes b{50%{opacity:.3}}
        .t{white-space:nowrap;overflow:hidden;text-overflow:ellipsis;max-width:46vw}
        button{all:unset;cursor:pointer;background:#2a2f3d;padding:5px 12px;border-radius:999px;font-weight:600}
        button:hover{background:#3a4152}</style>
        <div class="glow"></div><div class="bar"><span class="dot"></span><span class="t"></span><button title="Esc">Takeover (Esc)</button></div>`;
      sh.querySelector('button')!.addEventListener('click', () => chrome.runtime.sendMessage({ type: 'page.takeover' }).catch(() => {}));
      document.documentElement.appendChild(overlay);
      addEventListener('keydown', onKey, true);
    }
    const t = overlay.shadowRoot!.querySelector('.t');
    if (t) t.textContent = text || 'Agent kaam kar raha hai…';
  }

  /** Hide overlay while capturing screenshots so it does not confuse vision. */
  function overlayVisible(v: boolean) {
    if (overlay) overlay.style.display = v ? '' : 'none';
  }

  globalThis.__ba = {
    version: 3, seq, snapshot, locate, focusSelect, setValue, currentValue, selectOption,
    jsClick, clickAt, scroll, setOverlay, overlayVisible,
  };
})();

export {};
