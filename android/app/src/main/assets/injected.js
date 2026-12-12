"use strict";
(() => {
  // src/injected.ts
  (() => {
    if (globalThis.__ba?.version === 3) return;
    const REF_ATTR = "data-ba-ref";
    let seq = globalThis.__ba?.seq || 0;
    const INTERACTIVE = 'a[href],button,input:not([type=hidden]),select,textarea,summary,[contenteditable=""],[contenteditable="true"],[role=button],[role=link],[role=checkbox],[role=radio],[role=tab],[role=menuitem],[role=option],[role=switch],[role=combobox],[role=textbox],[role=searchbox],[role=slider],[role=spinbutton],[role=treeitem],[onclick],[tabindex]:not([tabindex="-1"])';
    const SECRET_NAME = /pass(word|code)?|\bpin\b|otp|one[- ]?time|cvv|cvc|security code|card ?number|\bssn\b|aadhaar|secret|api[ _-]?key/i;
    const SECRET_AUTOCOMPLETE = /one-time-code|cc-number|cc-csc|cc-exp|current-password|new-password/;
    function visible(el, r) {
      if (r.width < 2 || r.height < 2) return false;
      const s = getComputedStyle(el);
      return s.visibility !== "hidden" && s.display !== "none" && parseFloat(s.opacity || "1") > 0.05;
    }
    function implicitRole(el) {
      const tag = el.tagName.toLowerCase();
      const explicit = el.getAttribute("role");
      if (explicit) return explicit.split(" ")[0];
      if (tag === "a") return "link";
      if (tag === "button" || tag === "summary") return "button";
      if (tag === "select") return "combobox";
      if (tag === "textarea") return "textbox";
      if (tag === "input") {
        const t = (el.type || "text").toLowerCase();
        if (["button", "submit", "reset", "image"].includes(t)) return "button";
        if (t === "checkbox") return "checkbox";
        if (t === "radio") return "radio";
        if (t === "range") return "slider";
        if (t === "search") return "searchbox";
        return "textbox";
      }
      if (el.isContentEditable) return "textbox";
      return "generic";
    }
    function clean(s, max = 100) {
      const t = (s || "").replace(/\s+/g, " ").trim();
      return t.length > max ? t.slice(0, max - 1) + "\u2026" : t;
    }
    function accName(el) {
      const he = el;
      const aria = el.getAttribute("aria-label");
      if (aria) return clean(aria);
      const lb = el.getAttribute("aria-labelledby");
      if (lb) {
        const t = lb.split(/\s+/).map((id2) => el.ownerDocument.getElementById(id2)?.textContent || "").join(" ");
        if (t.trim()) return clean(t);
      }
      const id = el.getAttribute("id");
      if (id && /^(input|select|textarea)$/i.test(el.tagName)) {
        try {
          const l = el.ownerDocument.querySelector(`label[for="${CSS.escape(id)}"]`);
          if (l?.textContent?.trim()) return clean(l.textContent);
        } catch {
        }
      }
      const wrap = el.closest("label");
      if (wrap && wrap !== el && wrap.textContent?.trim()) return clean(wrap.textContent);
      if (el.tagName === "INPUT") {
        const t = el.type;
        if (["button", "submit", "reset"].includes(t)) return clean(el.value || t);
        if (t === "image") return clean(el.getAttribute("alt") || "submit");
      }
      const img = el.querySelector?.("img[alt]");
      const txt = clean(he.innerText || el.textContent || "", 100);
      if (txt) return txt;
      if (img) return clean(img.getAttribute("alt"));
      return clean(el.getAttribute("title") || el.getAttribute("name") || "");
    }
    function isSecret(el, name) {
      if (el.tagName !== "INPUT" && el.tagName !== "TEXTAREA") return false;
      const i = el;
      if ((i.type || "").toLowerCase() === "password") return true;
      const ac = (i.getAttribute("autocomplete") || "").toLowerCase();
      if (SECRET_AUTOCOMPLETE.test(ac)) return true;
      return SECRET_NAME.test(`${name} ${i.name} ${i.id} ${i.placeholder}`);
    }
    function refOf(el) {
      let r = el.getAttribute(REF_ATTR);
      if (!r) {
        r = "e" + ++seq;
        el.setAttribute(REF_ATTR, r);
        if (globalThis.__ba) globalThis.__ba.seq = seq;
      }
      return r;
    }
    function* roots(doc, ox = 0, oy = 0) {
      yield [doc, ox, oy];
      const all = doc.querySelectorAll("*");
      for (const el of all) {
        if (el.shadowRoot) yield* roots(el.shadowRoot, ox, oy);
        if (el.tagName === "IFRAME") {
          try {
            const f = el;
            const d = f.contentDocument;
            if (d) {
              const r = f.getBoundingClientRect();
              yield* roots(d, ox + r.left, oy + r.top);
            }
          } catch {
          }
        }
      }
    }
    function find(ref) {
      for (const [root, ox, oy] of roots(document)) {
        const el = root.querySelector(`[${REF_ATTR}="${ref}"]`);
        if (el) return { el, ox, oy };
      }
      return null;
    }
    function snapshot(opts = {}) {
      const maxEls = opts.maxElements ?? 250;
      const vw = innerWidth, vh = innerHeight;
      const out = [];
      let sensitive = false;
      const seen = /* @__PURE__ */ new Set();
      for (const [root, ox, oy] of roots(document)) {
        for (const el of root.querySelectorAll(INTERACTIVE)) {
          if (seen.has(el)) continue;
          seen.add(el);
          const r = el.getBoundingClientRect();
          if (!visible(el, r)) continue;
          const x = r.left + ox, y = r.top + oy;
          const inView = x + r.width > 0 && y + r.height > 0 && x < vw && y < vh;
          if (y > vh * 4 || y + r.height < -vh * 2) continue;
          const name = accName(el);
          const tag = el.tagName.toLowerCase();
          const e = {
            ref: refOf(el),
            role: implicitRole(el),
            name,
            tag,
            checked: !!el.checked || el.getAttribute("aria-checked") === "true",
            disabled: !!el.disabled || el.getAttribute("aria-disabled") === "true",
            inView,
            bbox: [Math.round(x), Math.round(y), Math.round(r.width), Math.round(r.height)]
          };
          if (tag === "input") e.inputType = (el.type || "text").toLowerCase();
          const ph = el.getAttribute("placeholder");
          if (ph) e.placeholder = clean(ph, 60);
          if (tag === "a") {
            const h = el.href;
            if (h && !h.startsWith("javascript:")) e.href = h.length > 120 ? h.slice(0, 120) : h;
          }
          if (tag === "select") {
            const s = el;
            e.options = Array.from(s.options).slice(0, 30).map((o) => clean(o.text, 40));
            e.value = clean(s.selectedOptions[0]?.text || "", 60);
          } else if (tag === "input" || tag === "textarea") {
            const v = el.value;
            if (isSecret(el, name)) {
              sensitive = true;
              if (v) e.value = el.type === "password" ? "[REDACTED:password]" : "[REDACTED:secret]";
            } else if (v && !["button", "submit", "reset", "checkbox", "radio"].includes(e.inputType || "")) {
              e.value = clean(v, 80);
            }
          } else if (el.isContentEditable) {
            e.value = clean(el.innerText, 80);
          }
          out.push(e);
        }
      }
      out.sort((a, b) => Number(b.inView) - Number(a.inView));
      const text = clean(document.body?.innerText || "", opts.maxText ?? 3e3);
      return {
        url: location.href,
        title: document.title,
        viewport: { width: vw, height: vh, dpr: devicePixelRatio || 1, scrollY: Math.round(scrollY), scrollHeight: document.documentElement.scrollHeight },
        elements: out.slice(0, maxEls),
        text: text.replace(/\b\d(?:[ -]?\d){12,18}\b/g, "[REDACTED:number]"),
        sensitivePage: sensitive
      };
    }
    function locate(ref) {
      const f = find(ref);
      if (!f) return { found: false };
      const el = f.el;
      el.scrollIntoView({ block: "center", inline: "center", behavior: "instant" });
      const r = el.getBoundingClientRect();
      let ox = 0, oy = 0;
      let w = el.ownerDocument.defaultView;
      while (w && w !== window && w.frameElement) {
        const fr = w.frameElement.getBoundingClientRect();
        ox += fr.left;
        oy += fr.top;
        w = w.parent;
      }
      const x = r.left + ox + r.width / 2, y = r.top + oy + r.height / 2;
      const top = document.elementFromPoint(x, y);
      const covered = !!top && top !== el && !el.contains(top) && !top.contains(el) && el.ownerDocument === document;
      return { found: true, x, y, w: r.width, h: r.height, covered, tag: el.tagName.toLowerCase() };
    }
    function focusSelect(ref) {
      const f = find(ref);
      if (!f) return false;
      const el = f.el;
      el.focus();
      if (el.isContentEditable) {
        const range = document.createRange();
        range.selectNodeContents(el);
        const sel = getSelection();
        sel?.removeAllRanges();
        sel?.addRange(range);
      } else if (typeof el.select === "function") {
        try {
          el.select();
        } catch {
        }
      }
      return true;
    }
    function setValue(ref, text) {
      const f = find(ref);
      if (!f) return false;
      const el = f.el;
      el.focus();
      if (el.isContentEditable) {
        el.textContent = text;
      } else {
        const proto = el.tagName === "TEXTAREA" ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
        Object.getOwnPropertyDescriptor(proto, "value")?.set?.call(el, text);
      }
      el.dispatchEvent(new Event("input", { bubbles: true }));
      el.dispatchEvent(new Event("change", { bubbles: true }));
      return true;
    }
    function currentValue(ref) {
      const f = find(ref);
      if (!f) return null;
      const el = f.el;
      return el.isContentEditable ? el.innerText : el.value ?? null;
    }
    function selectOption(ref, value) {
      const f = find(ref);
      if (!f) return { ok: false, detail: "element not found" };
      const el = f.el;
      if (el.tagName !== "SELECT") return { ok: false, detail: "not a <select>; click it and pick the option instead" };
      const want = value.trim().toLowerCase();
      const opt = Array.from(el.options).find((o) => o.text.trim().toLowerCase() === want || o.value.toLowerCase() === want) || Array.from(el.options).find((o) => o.text.toLowerCase().includes(want));
      if (!opt) return { ok: false, detail: `option "${value}" not found` };
      el.value = opt.value;
      el.dispatchEvent(new Event("input", { bubbles: true }));
      el.dispatchEvent(new Event("change", { bubbles: true }));
      return { ok: true, detail: `selected "${opt.text.trim()}"` };
    }
    function jsClick(ref) {
      const f = find(ref);
      if (!f) return false;
      const el = f.el;
      el.scrollIntoView({ block: "center" });
      for (const t of ["pointerdown", "mousedown", "pointerup", "mouseup"]) {
        el.dispatchEvent(new MouseEvent(t, { bubbles: true, cancelable: true, view: window }));
      }
      el.click();
      return true;
    }
    function clickAt(x, y) {
      const el = document.elementFromPoint(x, y);
      if (!el) return false;
      for (const t of ["pointerdown", "mousedown", "pointerup", "mouseup", "click"]) {
        el.dispatchEvent(new MouseEvent(t, { bubbles: true, cancelable: true, clientX: x, clientY: y, view: window }));
      }
      return true;
    }
    function scroll(direction, ref) {
      const amount = Math.round(innerHeight * 0.8) * (direction === "up" ? -1 : 1);
      if (ref) {
        const f = find(ref);
        if (f) {
          f.el.scrollBy({ top: amount, behavior: "instant" });
          return true;
        }
      }
      const before = scrollY;
      scrollBy({ top: amount, behavior: "instant" });
      return scrollY !== before;
    }
    let overlay = null;
    function onKey(e) {
      if (e.key === "Escape" && overlay) chrome.runtime.sendMessage({ type: "page.takeover" }).catch(() => {
      });
    }
    function setOverlay(show, text = "") {
      if (!show) {
        overlay?.remove();
        overlay = null;
        removeEventListener("keydown", onKey, true);
        return;
      }
      if (!overlay) {
        overlay = document.createElement("div");
        overlay.setAttribute("data-ba-overlay", "1");
        const sh = overlay.attachShadow({ mode: "open" });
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
        sh.querySelector("button").addEventListener("click", () => chrome.runtime.sendMessage({ type: "page.takeover" }).catch(() => {
        }));
        document.documentElement.appendChild(overlay);
        addEventListener("keydown", onKey, true);
      }
      const t = overlay.shadowRoot.querySelector(".t");
      if (t) t.textContent = text || "Agent kaam kar raha hai\u2026";
    }
    function overlayVisible(v) {
      if (overlay) overlay.style.display = v ? "" : "none";
    }
    globalThis.__ba = {
      version: 3,
      seq,
      snapshot,
      locate,
      focusSelect,
      setValue,
      currentValue,
      selectOption,
      jsClick,
      clickAt,
      scroll,
      setOverlay,
      overlayVisible
    };
  })();
})();
