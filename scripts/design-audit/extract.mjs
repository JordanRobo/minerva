#!/usr/bin/env bun
// Reusable computed-style extractor for the Impeccable-style restyle audits.
// Drives the ALREADY-RUNNING headless Chrome on :9244 over CDP (never launches
// or kills it). Connects, opens its own tab, optionally logs into the Minerva
// app (same-origin fetch), navigates, sets viewport + colour scheme, then reads
// getComputedStyle for a JSON spec of selectors and prints normalised values.
//
// Usage:
//   bun scripts/design-audit/extract.mjs \
//     --url <page-or-proto-url> \
//     --spec <spec.json> \
//     [--viewport 1280x800] [--scheme light|dark] \
//     [--app] [--login] [--wait-selector CSS] [--out file.json]
//
//   --app    it's the Minerva app (origin :3000): clear the theme pin to System
//            and, with --login, sign in via POST /api/auth/login first.
//   --login  perform the admin login (implies --app). Uses $MINERVA_EMAIL /
//            $MINERVA_PASSWORD, defaulting to the dev bootstrap account.
//   --wait-selector  CSS to wait for before measuring (default: body).
//
// Spec format: [{ "label": "card", "selector": ".table-card",
//                 "props": ["paddingTop","boxShadow",...] }, ...]
// A missing selector emits "MISSING:<selector>" for each prop.
//
// Colour normalisation: every value ending in "olor" (and boxShadow) is run
// through a 1x1 canvas fillStyle so `color(srgb …)` / `oklch(…)` computed in
// different colour spaces become comparable rgba() strings. Geometry props are
// returned verbatim.

const CDP = 'http://localhost:9244';
const APP_ORIGIN = process.env.MINERVA_ORIGIN || 'http://localhost:3000';

function arg(name, def) {
  const i = process.argv.indexOf('--' + name);
  return i >= 0 && process.argv[i + 1] && !process.argv[i + 1].startsWith('--') ? process.argv[i + 1] : def;
}
const has = (name) => process.argv.includes('--' + name);

const URL_ = arg('url', null);
const SPEC_PATH = arg('spec', null);
if (!URL_ || !SPEC_PATH) { console.error('need --url and --spec'); process.exit(2); }
const vp = (arg('viewport', '1280x800')).split('x').map(Number);
const scheme = arg('scheme', 'light');
const isApp = has('app') || has('login');
const doLogin = has('login');
const waitSel = arg('wait-selector', 'body');
const outPath = arg('out', null);
const spec = JSON.parse(await Bun.file(SPEC_PATH).text());

// --- connect to the existing browser ---------------------------------------
const ver = await (await fetch(CDP + '/json/version')).json();
const ws = new WebSocket(ver.webSocketDebuggerUrl);
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });

let msgId = 0;
const pending = new Map();
ws.onmessage = (ev) => {
  const m = JSON.parse(ev.data);
  if (m.id != null && pending.has(m.id)) {
    const { res, rej } = pending.get(m.id);
    pending.delete(m.id);
    m.error ? rej(new Error(JSON.stringify(m.error))) : res(m.result);
  }
};
function send(method, params = {}, sessionId) {
  const id = ++msgId;
  const payload = { id, method, params };
  if (sessionId) payload.sessionId = sessionId;
  return new Promise((res, rej) => {
    pending.set(id, { res, rej });
    ws.send(JSON.stringify(payload));
    setTimeout(() => { if (pending.has(id)) { pending.delete(id); rej(new Error('timeout ' + method)); } }, 30000);
  });
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
async function waitEval(page, expr, tries = 60) {
  for (let i = 0; i < tries; i++) {
    const r = await send('Runtime.evaluate', { expression: expr, returnByValue: true, awaitPromise: true }, page);
    if (r.result && r.result.value) return true;
    await sleep(250);
  }
  return false;
}

// --- open a tab ------------------------------------------------------------
const { targetId } = await send('Target.createTarget', { url: 'about:blank' });
const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true });
const page = sessionId;
try {
  await send('Runtime.enable', {}, page);
  await send('Page.enable', {}, page);

  if (isApp) {
    await send('Page.navigate', { url: APP_ORIGIN + '/login' }, page);
    await waitEval(page, `document.readyState === 'complete'`);
    // Clear any pinned theme so prefers-color-scheme emulation drives the app.
    await send('Runtime.evaluate', { expression: `try{localStorage.removeItem('minerva-theme')}catch(e){}` }, page);
    if (doLogin) {
      const email = process.env.MINERVA_EMAIL || 'admin@example.com';
      const pw = process.env.MINERVA_PASSWORD || 'password_123';
      const loginExpr = `(async () => {
        const r = await fetch('/api/auth/login', { method:'POST', credentials:'include',
          headers:{'content-type':'application/json'},
          body: JSON.stringify({ email: ${JSON.stringify(email)}, password: ${JSON.stringify(pw)} }) });
        return r.status; })()`;
      const lr = await send('Runtime.evaluate', { expression: loginExpr, returnByValue: true, awaitPromise: true }, page);
      if (lr.result.value !== 200 && lr.result.value !== 204) throw new Error('login failed: ' + lr.result.value);
    }
  }

  await send('Page.navigate', { url: URL_ }, page);
  await waitEval(page, `document.readyState === 'complete' && location.href !== 'about:blank'`);
  // Colour scheme BEFORE measuring (proto via media query; app via System).
  await send('Emulation.setEmulatedMedia', {
    media: '',
    features: [{ name: 'prefers-color-scheme', value: scheme === 'dark' ? 'dark' : 'light' }],
  }, page);
  await send('Emulation.setDeviceMetricsOverride', {
    width: vp[0], height: vp[1], deviceScaleFactor: 1, mobile: vp[0] < 900,
  }, page);
  await waitEval(page, `!!document.querySelector(${JSON.stringify(waitSel)})`);
  await sleep(450); // let fonts + Bits/layout settle

  // --- measure -------------------------------------------------------------
  const evalExpr = `(() => {
    const specs = ${JSON.stringify(spec)};
    const out = {};
    const cv = document.createElement('canvas'); cv.width = cv.height = 1;
    const ctx = cv.getContext('2d');
    const toRgba = (c) => {
      if (!c) return c;
      try { ctx.clearRect(0,0,1,1); ctx.fillStyle = '#000'; ctx.fillStyle = c; ctx.fillRect(0,0,1,1);
        const d = ctx.getImageData(0,0,1,1).data; return 'rgba(' + d[0]+','+d[1]+','+d[2]+','+(d[3]/255).toFixed(3)+')'; }
      catch(e) { return c; }
    };
    for (const s of specs) {
      const els = document.querySelectorAll(s.selector);
      out[s.label + '.count'] = els.length;
      const el = els[0];
      if (!el) { for (const p of s.props) out[s.label + '.' + p] = 'MISSING:' + s.selector; continue; }
      const cs = getComputedStyle(el);
      for (const p of s.props) {
        let v = cs[p];
        if (p === 'boxShadow') v = v; // keep raw; compare geo+colour downstream
        else if (/olor$/i.test(p) || p === 'fill' || p === 'stroke') v = toRgba(v);
        out[s.label + '.' + p] = v;
      }
      if (s.text) out[s.label + '.text'] = (el.textContent || '').replace(/\\s+/g, ' ').trim().slice(0, 160);
    }
    out.__viewport = [innerWidth, innerHeight];
    out.__href = location.href;
    out.__dark = document.documentElement.classList.contains('dark') || matchMedia('(prefers-color-scheme: dark)').matches;
    return out;
  })()`;
  const res = await send('Runtime.evaluate', { expression: evalExpr, returnByValue: true, awaitPromise: true }, page);
  const json = JSON.stringify(res.result.value, null, 2);
  if (outPath) { await Bun.write(outPath, json); console.error('wrote ' + outPath); }
  else console.log(json);
} finally {
  try { await send('Target.closeTarget', { targetId }); } catch {}
  ws.close();
}
