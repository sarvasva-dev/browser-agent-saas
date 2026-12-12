import { createRequire } from 'node:module'; const require = createRequire(import.meta.url); const { chromium } = require('playwright');
const ext = new URL('../dist', import.meta.url).pathname;
const ctx = await chromium.launchPersistentContext(require('node:os').tmpdir() + '/ba-profile-' + Date.now(), {
  headless: true, channel: 'chromium', args: [`--disable-extensions-except=${ext}`, `--load-extension=${ext}`],
  viewport: { width: 1200, height: 800 },
});
let [sw] = ctx.serviceWorkers();
if (!sw) sw = await ctx.waitForEvent('serviceworker');
const extId = sw.url().split('/')[2];
console.log('ext id', extId);
sw.on?.('console', (m) => console.log('[sw]', m.text()));
ctx.on('weberror', (e) => console.log('[weberror]', e.error().message));
const form = await ctx.newPage();
await form.goto('http://127.0.0.1:8787/demo/form');
await form.fill('#pw', 'hunter2secret');
const panel = await ctx.newPage();
await panel.goto(`chrome-extension://${extId}/sidepanel.html`);
await panel.waitForSelector('#vSettings:not(.hidden)');
await panel.fill('#sToken', 'e2e-token-0123456789abcdef');
await panel.click('#btnSave');
await panel.waitForFunction(() => document.getElementById('conn').textContent.includes('Live'), null, { timeout: 15000 });
console.log('connected');
await panel.screenshot({ path: new URL('./out/panel-idle.png', import.meta.url).pathname });
await form.bringToFront();
await panel.evaluate(() => { const g = document.getElementById('goal'); g.value = 'Demo form mein mera naam Sarvasva, email sarvasva@example.com, country India bhar ke register kar do'; g.dispatchEvent(new Event('input')); document.getElementById('btnStart').click(); });
await panel.waitForSelector('#approval:not(.hidden)', { timeout: 60000 });
console.log('approval shown:', await panel.textContent('#aPreview'));
await panel.screenshot({ path: new URL('./out/panel-approval.png', import.meta.url).pathname });
await form.screenshot({ path: new URL('./out/form-before-submit.png', import.meta.url).pathname });
await panel.click('#approval button[data-d="ONCE"]');
for (let i = 0; i < 12; i++) { if (await panel.$('#done:not(.hidden)')) break; await new Promise(r=>setTimeout(r,5000)); console.log('status:', await panel.textContent('#rStatus'), '| form:', await form.evaluate(()=>document.getElementById('ok').textContent)); }
console.log('done:', await panel.textContent('#dTitle'), '|', await panel.textContent('#dSummary'), '|', await panel.textContent('#dStats'));
console.log('steps:', (await panel.$$eval('#steps li', (l) => l.map((x) => x.className + ' ' + x.textContent))).join('\n  '));
await panel.screenshot({ path: new URL('./out/panel-done.png', import.meta.url).pathname });
await form.screenshot({ path: new URL('./out/form-after.png', import.meta.url).pathname });
console.log('form result:', await form.textContent('#ok'));
await ctx.close();
