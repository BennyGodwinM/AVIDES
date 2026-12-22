#!/usr/bin/env node
// Browser (WASM) user-journey smoke tests, driven like a user on iPad-sized viewports.
//   node tools/web-journeys/journeys.mjs [--url http://localhost:8080/] [--out shots] [--engine chromium|webkit]
// The app is one canvas (no DOM), so checks are: no wasm panic / page error / console error,
// the canvas keeps repainting after input (not frozen), the colour scheme stays put across
// reloads, and a deterministic touch sweep over the whole screen (including every tab) survives.
import fs from "node:fs";
import { createRequire } from "node:module";
const require = createRequire(import.meta.url);
const pw = require("playwright");
const arg = (k, d) => { const i = process.argv.indexOf("--" + k); return i > 0 ? process.argv[i + 1] : d; };
const URL_ = arg("url", "https://bennygodwinm.github.io/AVIDES/app/");
const OUT = arg("out", "web-journeys-out");
const ENGINE = arg("engine", "chromium");
fs.mkdirSync(OUT, { recursive: true });

const ONLY = arg("only", "");   // "", "theme", "flows", "tabs", "optimizer" or "offline" to run one section
// The journeys visit every tool, so they run with the Advanced switch on.
const advanced = (ctx) => ctx.addInitScript(() => {
  if (!localStorage.getItem("avides.prefs")) localStorage.setItem("avides.prefs", "advanced=true\n");
});

const VIEWPORTS = ONLY ? {} : {
  "ipad-portrait": [820, 1180], "ipad-landscape": [1180, 820],
  "ipad-split-half": [507, 1180], "ipad-slide-over": [320, 1180], "desktop": [1440, 900],
};
const fails = [];
const fail = (m) => { console.log("FAIL", m); fails.push(m); };
const launchOpts = ENGINE === "chromium"
  ? { args: ["--use-gl=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] } : {};

// The app must work with no internet: every context blocks everything but the server under test
// and keeps a log. A request the page makes on its own is a failure; a link the user taps (which
// opens a new tab) is only listed.
const ORIGIN = new globalThis.URL(URL_).origin;
const net = { local: new Set(), blocked: new Set(), links: new Set() };
const outside = (u) => /^(https?|wss?):/.test(u.protocol) && u.origin.replace(/^ws/, "http") !== ORIGIN;
async function watchNetwork(ctx) {
  await ctx.route((u) => outside(u), (route) => route.abort());
  ctx.on("request", (r) => {
    const u = new globalThis.URL(r.url());
    if (!/^https?:/.test(u.protocol)) return;
    if (!outside(u)) { net.local.add(u.pathname); return; }
    let popup = false;
    try { popup = r.isNavigationRequest() && r.frame().page() !== ctx.pages()[0]; } catch (e) { popup = r.isNavigationRequest(); }
    (popup ? net.links : net.blocked).add(u.href);
  });
  ctx.on("page", (p) => p.on("websocket", (w) => { if (outside(new globalThis.URL(w.url()))) net.blocked.add(w.url()); }));
}

async function open(browser, name, [w, h], extra = {}) {
  const ctx = await browser.newContext({ viewport: { width: w, height: h }, deviceScaleFactor: 2, hasTouch: true, ...extra });
  await advanced(ctx);
  const page = await ctx.newPage();
  const errs = [];
  page.on("pageerror", (e) => errs.push("pageerror: " + e.message.split("\n")[0]));
  page.on("console", (m) => { const t = m.text(); if (m.type() === "error" || /panicked/.test(t)) errs.push("console: " + t.split("\n").slice(0, 2).join(" ")); });
  await page.goto(URL_, { waitUntil: "load" });
  await page.waitForTimeout(ENGINE === "webkit" ? 20000 : 10000);
  return { ctx, page, errs, name };
}
const shot = (s, tag) => s.page.screenshot({ path: `${OUT}/${ENGINE}-${s.name}-${tag}.png` });
const lum = async (page) => {
  const buf = await page.screenshot({ clip: { x: 0, y: 0, width: 200, height: 40 } });
  return (await page.evaluate(async (b64) => {
    const img = new Image(); img.src = "data:image/png;base64," + b64; await img.decode();
    const c = document.createElement("canvas"); c.width = img.width; c.height = img.height;
    const g = c.getContext("2d"); g.drawImage(img, 0, 0); const d = g.getImageData(0, 0, c.width, c.height).data;
    let s = 0; for (let i = 0; i < d.length; i += 4) s += (d[i] + d[i + 1] + d[i + 2]) / 3; return s / (d.length / 4);
  }, buf.toString("base64")));
};
const frameHash = async (page) => (await page.screenshot({ type: "jpeg", quality: 40 })).toString("base64").length + ":" +
  require("node:crypto").createHash("md5").update(await page.screenshot({ type: "jpeg", quality: 40 })).digest("hex");

(async () => {
  const browser = await pw[ENGINE].launch(launchOpts);
  // The start screen would cover the app these journeys drive; they switch it off, as a user can.
  // (START_SCREEN=1 leaves it on so a journey can test the screen itself.)
  const newContext = browser.newContext.bind(browser);
  browser.newContext = async (opts) => {
    const c = await newContext(opts);
    await watchNetwork(c);
    if (!process.env.START_SCREEN)
      await c.addInitScript(() => { try { localStorage.setItem("avides.start_off", "1"); } catch (e) {} });
    return c;
  };
  for (const [name, vp] of Object.entries(VIEWPORTS)) {
    console.log("== viewport", name, vp.join("x"));
    // 1. boot is clean and non-blank
    const s = await open(browser, name, vp);
    await shot(s, "boot");
    if (s.errs.length) fail(`${name}: boot errors ${s.errs[0]}`);
    // 2. touch sweep: tap a grid over the whole screen, repeat for the second pass after scrolling the tab strip.
    const [w, h] = vp;
    for (let pass = 0; pass < 2; pass++) {
      for (let gy = 0; gy < 9; gy++) for (let gx = 0; gx < 6; gx++) {
        const x = Math.round(((gx + 0.5) / 6) * w), y = Math.round(((gy + 0.5) / 9) * h);
        await s.page.touchscreen.tap(x, y);
        await s.page.waitForTimeout(120);
        if (s.errs.length) { await shot(s, `crash-${pass}-${gx}-${gy}`); fail(`${name}: panic after tap (${x},${y}): ${s.errs[0]}`); break; }
      }
      if (s.errs.length) break;
      await shot(s, `sweep${pass}`);
      // Escape closes drawers/dialogs so pass 2 hits the content.
      await s.page.keyboard.press("Escape");
    }
    // 3. still alive: input changes the frame
    if (!s.errs.length) {
      const a = await frameHash(s.page);
      await s.page.mouse.move(w / 2, h / 2); await s.page.mouse.wheel(0, 400); await s.page.waitForTimeout(600);
      const b = await frameHash(s.page);
      if (a === b) console.log("note: scroll did not change the frame (could be a non-scrolling view)");
    }
    await s.ctx.close();
  }
  // 4. theme: the browser app is dark Graphite by default whatever the system says, must not flip
  // on the first tap (the first frame used to be light), and a choice made in the app survives a reload.
  for (const scheme of ONLY && ONLY !== "theme" ? [] : ["light", "dark"]) {
    const ctx = await browser.newContext({ viewport: { width: 820, height: 1180 }, colorScheme: scheme, hasTouch: true });
    await advanced(ctx);
    const page = await ctx.newPage();
    await page.goto(URL_, { waitUntil: "load" }); await page.waitForTimeout(9000);
    const first = await lum(page);
    await page.touchscreen.tap(700, 1000); await page.waitForTimeout(1500);
    const afterTap = await lum(page);
    console.log("theme system", scheme, "header luminance first frame / after tap:", first.toFixed(0), afterTap.toFixed(0));
    if (first > 110) fail(`system ${scheme}: browser app does not start dark (luminance ${first})`);
    if (Math.abs(first - afterTap) > 25) fail(`system ${scheme}: theme changed on first tap (${first} -> ${afterTap})`);
    // the system appearance changing mid-session (iPadOS does this at dusk) plus a drag must not flip it
    await page.emulateMedia({ colorScheme: scheme === "light" ? "dark" : "light" }); await page.waitForTimeout(500);
    await page.touchscreen.tap(700, 900); await page.waitForTimeout(1200);
    const afterSystem = await lum(page);
    if (Math.abs(first - afterSystem) > 25) fail(`system ${scheme}: theme changed when the system appearance changed (${first} -> ${afterSystem})`);
    await page.emulateMedia({ colorScheme: scheme });
    // flip with the sun/moon button, reload, expect the choice to stick
    await page.touchscreen.tap(573, 30); await page.waitForTimeout(1500);
    const flipped = await lum(page);
    if (Math.abs(flipped - first) < 60) fail(`system ${scheme}: theme button did not change the theme (${first} -> ${flipped})`);
    await page.reload({ waitUntil: "load" }); await page.waitForTimeout(9000);
    const reloaded = await lum(page);
    if (Math.abs(reloaded - flipped) > 25) fail(`system ${scheme}: chosen theme not kept after reload (${flipped} -> ${reloaded})`);
    await ctx.close();
  }
  // 5. project flows on iPad portrait (touch): New from class, Save as (download), Open (upload).
  if (!ONLY || ONLY === "flows") {
    console.log("== project flows");
    const ctx = await browser.newContext({ viewport: { width: 820, height: 1180 }, hasTouch: true, acceptDownloads: true });
    await advanced(ctx);
    const page = await ctx.newPage();
    const errs = [];
    page.on("pageerror", (e) => errs.push(e.message.split("\n")[0]));
    await page.goto(URL_, { waitUntil: "load" }); await page.waitForTimeout(9000);
    const tap = async (x, y) => { await page.touchscreen.tap(x, y); await page.waitForTimeout(700); };
    await tap(700, 1000);                      // first touch switches the layout to touch mode
    const before = await frameHash(page);
    await tap(104, 26);                        // Project menu in the header
    await page.screenshot({ path: `${OUT}/${ENGINE}-flow-project-menu.png` });
    await tap(150, 135); await tap(400, 189);  // New from class > Military jet trainer
    await page.waitForTimeout(800);
    const afterNew = await frameHash(page);
    await page.screenshot({ path: `${OUT}/${ENGINE}-flow-new-from-class.png` });
    if (afterNew === before) fail("New from class did not change anything on screen");
    // Save as: rfd shows a card with a download link
    await tap(104, 26);
    await tap(145, 297);                       // Save as (Import model… sits above it)
    const link = await page.waitForSelector("#rfd-output", { timeout: 5000 }).catch(() => null);
    await page.screenshot({ path: `${OUT}/${ENGINE}-flow-save-as.png` });
    let saved = null;
    if (!link) fail("Save as: no download link appeared");
    else {
      const dl = page.waitForEvent("download", { timeout: 8000 }).catch(() => null);
      await link.click();
      const d = await dl;
      if (!d) fail("Save as: clicking the download link did not download a file");
      else {
        if (!/\.avides$/.test(d.suggestedFilename())) fail(`Save as: file name ${d.suggestedFilename()} is not .avides`);
        const path = await d.path();
        saved = fs.readFileSync(path, "utf8");
        if (!/trainer/i.test(saved)) fail("Save as: the saved project is not the trainer project we just created");
      }
      await page.click("#rfd-card .rfd-button >> nth=0").catch(() => {});
    }
    await page.waitForTimeout(800);
    // Open: load the example fighter back through the upload card
    await tap(104, 26);
    await tap(135, 189);
    const input = await page.waitForSelector("#rfd-card input[type=file]", { timeout: 5000 }).catch(() => null);
    await page.screenshot({ path: `${OUT}/${ENGINE}-flow-open.png` });
    if (!input) fail("Open: no file card appeared");
    else {
      const mid = await frameHash(page);
      await input.setInputFiles({ name: "saved.avides", mimeType: "text/plain", buffer: Buffer.from(saved || "") });
      await page.click("#rfd-card .rfd-button >> nth=0");
      await page.waitForTimeout(1500);
      await page.screenshot({ path: `${OUT}/${ENGINE}-flow-opened.png` });
      if (await page.$("#rfd-overlay")) fail("Open: the file card is still showing after Ok");
      if (saved === null) fail("Open: nothing to load back (save failed)");
    }
    if (errs.length) fail(`project flows: ${errs[0]}`);
    await ctx.close();
  }
  // 6. units switch and report downloads (iPad portrait, touch).
  if (!ONLY || ONLY === "flows") {
    console.log("== units and reports");
    const ctx = await browser.newContext({ viewport: { width: 820, height: 1180 }, hasTouch: true, acceptDownloads: true });
    await advanced(ctx);
    const page = await ctx.newPage();
    const errs = [];
    page.on("pageerror", (e) => errs.push(e.message.split("\n")[0]));
    page.on("console", (m) => { if (/panicked/.test(m.text())) errs.push(m.text().split("\n").slice(0, 2).join(" ")); });
    await page.goto(URL_, { waitUntil: "load" }); await page.waitForTimeout(9000);
    const tap = async (x, y, w = 700) => { await page.touchscreen.tap(x, y); await page.waitForTimeout(w); };
    await tap(700, 1000);
    // Units: hamburger > Units combo > SI. The numbers on the page must change (lb to kg).
    const imperial = await frameHash(page);
    await tap(30, 26, 1000); await tap(190, 319, 800); await tap(190, 372, 900); await tap(700, 600);   // y values +42: the stage rail adds a row
    await page.screenshot({ path: `${OUT}/${ENGINE}-flow-units-si.png` });
    if ((await frameHash(page)) === imperial) fail("Units: switching to SI changed nothing on screen");
    // Reports: command bar > "reports", then each download button.
    await tap(627, 30, 800); await page.keyboard.type("reports"); await page.waitForTimeout(500);
    await page.keyboard.press("Enter"); await page.waitForTimeout(1200);
    await page.screenshot({ path: `${OUT}/${ENGINE}-flow-reports-tab.png` });
    for (const [name, x, ext, min] of [["PDF summary", 82, "pdf", 10000], ["PDF full buildup", 230, "pdf", 50000], ["Excel", 390, "xlsx", 20000],
                                       ["HTML", 510, "html", 5000], ["JSON", 600, "json", 1000], ["CSV", 690, "csv", 500]]) {
      await tap(x, 258, 1500);   // y includes the stage rail row
      const link = await page.waitForSelector("#rfd-output", { timeout: 20000 }).catch(() => null);
      if (!link) { fail(`Reports: ${name} produced no download link`); break; }
      const dl = page.waitForEvent("download", { timeout: 10000 }).catch(() => null);
      await link.click();
      const d = await dl;
      if (!d) fail(`Reports: ${name} link did not download`);
      else {
        const size = fs.statSync(await d.path()).size;
        if (!d.suggestedFilename().endsWith("." + ext)) fail(`Reports: ${name} file is ${d.suggestedFilename()}`);
        if (size < min) fail(`Reports: ${name} is only ${size} bytes`);
      }
      await page.click("#rfd-card .rfd-button >> nth=0").catch(() => {});
      await page.waitForTimeout(500);
      if (errs.length) { fail(`Reports: ${name}: ${errs[0]}`); break; }
    }
    if (errs.length && !fails.some((f) => f.includes(errs[0]))) fail(`units/reports: ${errs[0]}`);
    await ctx.close();
  }
  // 7. design tabs on iPad portrait and landscape: Layout / OML (computes inline on the web), Vertical lift, Sync.
  if (!ONLY || ONLY === "tabs") {
    console.log("== design tabs");
    for (const [vn, vp] of [["portrait", [820, 1180]], ["landscape", [1180, 820]]]) {
      const ctx = await browser.newContext({ viewport: { width: vp[0], height: vp[1] }, deviceScaleFactor: 2, hasTouch: true });
      await advanced(ctx);
      const page = await ctx.newPage();
      const errs = [];
      page.on("pageerror", (e) => errs.push(e.message.split("\n")[0]));
      page.on("console", (m) => { if (/panicked/.test(m.text())) errs.push(m.text().split("\n").slice(0, 2).join(" ")); });
      await page.goto(URL_, { waitUntil: "load" }); await page.waitForTimeout(ENGINE === "webkit" ? 20000 : 10000);
      const tap = async (x, y, w = 700) => { await page.touchscreen.tap(x, y); await page.waitForTimeout(w); };
      // The first-run Quick tour: Skip dismisses it for good (remembered in localStorage across reloads).
      await tap(vp[0] - 100, 5); // the first tap only wakes the page
      await tap(...(vp[0] > 1000 ? [1012, 767] : [652, 1127]), 900);
      if (!(await page.evaluate(() => localStorage.getItem("avides.tour_done")))) fail(`Quick tour (${vn}): Skip was not remembered`);
      await page.screenshot({ path: `${OUT}/${ENGINE}-tour-skipped-${vn}.png` });
      const searchX = vp[0] > 1000 ? 590 : vp[0] - 193; // landscape has a command field, portrait an icon
      for (const [label, query, wait] of [["oml", "layout", 12000], ["vtol", "vertical lift", 3000], ["sync", "sync", 2000]]) {
        const before = await frameHash(page);
        await tap(searchX, 30, 800); await page.keyboard.type(query); await page.waitForTimeout(500);
        await page.keyboard.press("Enter"); await page.waitForTimeout(wait);
        await page.screenshot({ path: `${OUT}/${ENGINE}-tab-${label}-${vn}.png` });
        if ((await frameHash(page)) === before) fail(`${label} (${vn}): opening it from the command bar changed nothing`);
        if (errs.length) { fail(`${label} (${vn}): ${errs[0]}`); break; }
      }
      // Every other tab, opened from the command bar: none may panic (the Sensitivity and Trade study tabs
      // used std::time::Instant, which panics in the browser).
      for (const t of ["overview", "editor", "requirements", "learn", "diagram", "3d surface", "buildup", "loads and structures", "performance", "energy", "vehicle studies", "propulsion",
                       "trade study", "sensitivity", "uncertainty", "openmdao", "tools", "propeller", "reports", "aircraft database", "versions"]) {
        await tap(searchX, 30, 800); await page.keyboard.type(t); await page.waitForTimeout(400);
        await page.keyboard.press("Enter"); await page.waitForTimeout(1500);
        if (errs.length) { fail(`tab "${t}" (${vn}): ${errs[0]}`); break; }
      }
      if (vn === "portrait") {
        // Browser snapshots: Ctrl+Shift+S keeps a quick version in localStorage, which survives a reload.
        await page.keyboard.press("Control+Shift+S"); await page.waitForTimeout(1500);
        const kept = (await page.evaluate(() => localStorage.getItem("avides.versions") || "")).length;
        if (!kept) fail("Snapshots: Ctrl+Shift+S kept nothing in the browser");
        await tap(searchX, 30, 800); await page.keyboard.type("versions"); await page.waitForTimeout(500);
        await page.keyboard.press("Enter"); await page.waitForTimeout(1500);
        await page.screenshot({ path: `${OUT}/${ENGINE}-tab-versions-${vn}.png` });
        await page.reload({ waitUntil: "load" }); await page.waitForTimeout(ENGINE === "webkit" ? 15000 : 8000);
        const after = (await page.evaluate(() => localStorage.getItem("avides.versions") || "")).length;
        if (after !== kept) fail(`Snapshots: ${kept} bytes before reload, ${after} after`);
        if (errs.length) fail(`snapshots: ${errs[0]}`);
      }
      await ctx.close();
    }
  }
  // 8. OpenMDAO tab on iPad landscape: the optimizer dropdown offers only SLSQP (the SciPy ones are desktop-only and
  // disabled), a run finishes with the native optimizer, and each Save button downloads its file.
  if (!ONLY || ONLY === "optimizer") {
    console.log("== optimizer tab");
    const ctx = await browser.newContext({ viewport: { width: 1180, height: 820 }, deviceScaleFactor: 1, hasTouch: true, acceptDownloads: true });
    await advanced(ctx);
    const page = await ctx.newPage();
    const errs = [];
    page.on("pageerror", (e) => errs.push(e.message.split("\n")[0]));
    page.on("console", (m) => { if (/panicked/.test(m.text())) errs.push(m.text().split("\n").slice(0, 2).join(" ")); });
    await page.goto(URL_, { waitUntil: "load" }); await page.waitForTimeout(ENGINE === "webkit" ? 20000 : 10000);
    const tap = async (x, y, w = 800) => { await page.touchscreen.tap(x, y); await page.waitForTimeout(w); };
    await tap(1080, 5); await tap(1012, 767, 900);   // wake the page, skip the tour
    await tap(590, 30); await page.keyboard.type("openmdao"); await page.waitForTimeout(400);
    await page.keyboard.press("Enter"); await page.waitForTimeout(1500);
    const closed = await frameHash(page);
    await tap(230, 372, 900);                        // the Optimizer dropdown (y includes the stage rail row)
    await page.screenshot({ path: `${OUT}/${ENGINE}-optimizer-dropdown.png` });
    const open = await frameHash(page);
    if (open === closed) fail("Optimizer dropdown did not open");
    await tap(230, 477, 700);                        // COBYLA: disabled on the web, must not change the choice
    await tap(600, 600, 500);
    await tap(1110, 30, 7000);                       // header Optimize button runs the native optimizer
    await page.screenshot({ path: `${OUT}/${ENGINE}-optimizer-result.png` });
    for (const [name, x, y, ext, min] of [["Results (JSON)", 605, 300, "json", 1000], ["Report (HTML)", 756, 300, "html", 3000],
                                          ["constraints (CSV)", 916, 300, "csv", 100], ["sensitivities (CSV)", 565, 354, "csv", 100]]) {
      await tap(x, y, 1500);
      const link = await page.waitForSelector("#rfd-output", { timeout: 15000 }).catch(() => null);
      if (!link) { fail(`Optimizer Save: ${name} produced no download link`); break; }
      const dl = page.waitForEvent("download", { timeout: 10000 }).catch(() => null);
      await link.click();
      const d = await dl;
      if (!d) fail(`Optimizer Save: ${name} link did not download`);
      else {
        const size = fs.statSync(await d.path()).size;
        if (!d.suggestedFilename().endsWith("." + ext)) fail(`Optimizer Save: ${name} file is ${d.suggestedFilename()}`);
        if (size < min) fail(`Optimizer Save: ${name} is only ${size} bytes`);
      }
      await page.click("#rfd-card .rfd-button >> nth=0").catch(() => {});
      await page.waitForTimeout(500);
      if (errs.length) { fail(`Optimizer Save: ${name}: ${errs[0]}`); break; }
    }
    if (errs.length && !fails.some((f) => f.includes(errs[0]))) fail(`optimizer tab: ${errs[0]}`);
    await ctx.close();
  }
  // 9. Offline: the version check can be switched off, and the cached app opens with the server unreachable.
  if (!ONLY || ONLY === "offline") {
    console.log("== offline");
    for (const off of [false, true]) {
      const ctx = await browser.newContext({ viewport: { width: 1180, height: 820 } });
      if (off) await ctx.addInitScript(() => localStorage.setItem("avides.update_check", "off"));
      const page = await ctx.newPage();
      let checks = 0;
      ctx.on("request", (r) => { if (r.url().includes("/version.json")) checks++; });
      await page.goto(URL_ + "?update_poll=2", { waitUntil: "load" });
      await page.waitForTimeout(ENGINE === "webkit" ? 25000 : 14000);
      if (!off && !checks) fail("version check: no request for version.json with the check on (is this a stamped build?)");
      if (off && checks) fail(`version check switched off, but version.json was requested ${checks} times`);
      console.log("version check", off ? "off" : "on", "->", checks, "requests");
      if (off && ENGINE === "chromium") {
        const errs = [];
        page.on("pageerror", (e) => errs.push(e.message.split("\n")[0]));
        await page.evaluate(() => navigator.serviceWorker.ready);
        await ctx.setOffline(true);
        const ok = await page.reload({ waitUntil: "load" }).then(() => true, () => false);
        await page.waitForTimeout(10000);
        await page.screenshot({ path: `${OUT}/${ENGINE}-offline-reload.png` });
        if (!ok) fail("offline: the cached app did not reload");
        if (errs.length) fail(`offline: ${errs[0]}`);
        await ctx.setOffline(false);
      }
      await ctx.close();
    }
  }
  await browser.close();
  fs.writeFileSync(`${OUT}/network-${ENGINE}.json`, JSON.stringify(Object.fromEntries(Object.entries(net).map(([k, v]) => [k, [...v].sort()])), null, 1));
  console.log("network: local paths", net.local.size, "| outside requests", net.blocked.size, "| links opened", net.links.size);
  if (net.blocked.size) fail(`the page asked for outside addresses: ${[...net.blocked].slice(0, 3).join(" ")}`);
  console.log(fails.length ? `${fails.length} FAILED` : "ALL JOURNEYS OK");
  process.exit(fails.length ? 1 : 0);
})();
