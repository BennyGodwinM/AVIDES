// Usage: node record.mjs <script.mjs> <outdir>
// A script exports {name, size:[w,h], steps:[{cap, hold, act}]}. act(p,h) uses h.click(x,y), h.wait(ms).
import { createRequire } from "node:module";
import fs from "node:fs";
import crypto from "node:crypto";
import { spawn, execFileSync } from "node:child_process";
const require = createRequire(import.meta.url);
const pw = require("playwright");
const [,, scriptPath, outDir] = process.argv;
const S = (await import(new URL(scriptPath, "file://" + process.cwd() + "/"))).default;
fs.mkdirSync(outDir, { recursive: true });
const [W, H] = S.size; // CSS px; frames are 2x (4K when 1920x1080)
const b = await pw.chromium.launch({ args: ["--use-gl=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist", "--force-device-scale-factor=2", `--window-size=${W},${H}`] });
const ctx = await b.newContext({ viewport: null });
const p = await ctx.newPage();
if (!S.showTour) await p.addInitScript(() => { try { localStorage.setItem("avides.tour_done", "1"); } catch (e) {} });
await p.addInitScript(() => {
  addEventListener("DOMContentLoaded", () => {
    const c = document.createElement("div");
    c.style.cssText = "position:fixed;left:0;top:0;width:18px;height:18px;margin:-9px 0 0 -9px;border-radius:50%;background:rgba(255,255,255,.85);border:2px solid #3b82f6;pointer-events:none;z-index:99999;transition:transform .45s ease";
    document.body.appendChild(c); window.__cur = c;
  });
});
const VOICE = process.env.PIPER_VOICE ?? "voices/en_US-ryan-high.onnx";
const wavs = []; // [startSec, file]
function tts(text, n) {
  const f = `${outDir}/vo-${n}.wav`;
  if (!process.env.KOKORO_PY) execFileSync(process.env.PIPER_PYTHON ?? "python3", ["-m", "piper", "-m", VOICE, "--length-scale", "1.05", "-f", f], { input: text, stdio: ["pipe", "ignore", "ignore"] });
  const d = parseFloat(execFileSync("ffprobe", ["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", f]).toString());
  return [f, d];
}
if (process.env.KOKORO_PY) { // pre-render all narration in one Kokoro process so capture never stalls
  const jobs = S.steps.filter((s) => s.say).map((s, i) => [s.say, `${outDir}/vo-${i}.wav`]);
  fs.mkdirSync(`${outDir}/cache`, { recursive: true }); // reuse narration whose text and voice did not change
  for (const j of jobs) { const k = `${outDir}/cache/${crypto.createHash("sha1").update((process.env.KOKORO_VOICE ?? "bm_george") + j[0]).digest("hex")}.wav`; j.push(k); }
  fs.writeFileSync(`${outDir}/jobs.json`, JSON.stringify(jobs));
  execFileSync(process.env.KOKORO_PY, [new URL("./tts_kokoro.py", import.meta.url).pathname, `${outDir}/jobs.json`], { stdio: "inherit" });
}
function dataUrl(f) { return `data:${f.endsWith(".png") ? "image/png" : "image/jpeg"};base64,` + fs.readFileSync(f).toString("base64"); }
const texImg = {}; // LaTeX string -> data URL
{ const all = [...new Set(S.steps.flatMap((s) => s.tex ?? []))];
  if (all.length) { fs.mkdirSync(`${outDir}/tex`, { recursive: true });
    const jobs = all.map((t) => [t, `${outDir}/tex/${crypto.createHash("sha1").update(t).digest("hex")}.png`]);
    fs.writeFileSync(`${outDir}/tex.json`, JSON.stringify(jobs));
    execFileSync(process.env.TEX_PY ?? "python3", [new URL("./tex2png.py", import.meta.url).pathname, `${outDir}/tex.json`], { stdio: "inherit" });
    for (const [t, f] of jobs) texImg[t] = dataUrl(f); } }
const photoImg = {}; for (const s of S.steps) if (s.photo && !photoImg[s.photo]) photoImg[s.photo] = dataUrl(s.photo);
const ui = {
  async lower(p, text) { await p.evaluate((t) => { let e = document.getElementById("__lt"); if (!e) { e = document.createElement("div"); e.id = "__lt"; e.style.cssText = "position:fixed;left:50%;bottom:34px;transform:translateX(-50%);max-width:70%;padding:14px 28px;border-radius:14px;background:rgba(10,10,12,.88);border:1px solid #2f6feb;color:#fff;font:600 26px Inter,sans-serif;text-align:center;z-index:99998;transition:opacity .35s;pointer-events:none"; document.body.appendChild(e); } e.textContent = t; e.style.opacity = t ? 1 : 0; }, text || ""); },
  async ring(p, r) { await p.evaluate((r) => { let e = document.getElementById("__ring"); if (!e) { e = document.createElement("div"); e.id = "__ring"; e.style.cssText = "position:fixed;border:3px solid #fbbf24;border-radius:10px;box-shadow:0 0 0 9999px rgba(0,0,0,.45);z-index:99997;pointer-events:none;transition:all .4s ease"; document.body.appendChild(e); } if (!r) { e.style.opacity = 0; return; } e.style.opacity = 1; e.style.left = r[0] + "px"; e.style.top = r[1] + "px"; e.style.width = r[2] + "px"; e.style.height = r[3] + "px"; }, r || null); },
  async card(p, title, sub, eq, photo, credit) { await p.evaluate(([t, s, q, ph, cr]) => { let e = document.getElementById("__card"); if (!e) { e = document.createElement("div"); e.id = "__card"; e.style.cssText = "position:fixed;inset:0;background:#000;color:#fff;z-index:100000;display:flex;flex-direction:column;align-items:center;justify-content:center;font-family:Inter,sans-serif;transition:opacity .6s;pointer-events:none"; document.body.appendChild(e); } if (!t) { e.style.opacity = 0; return; } e.innerHTML = ph ? `<div style="position:absolute;inset:0;display:flex;align-items:center;justify-content:${q ? 'flex-start' : 'center'};align-items:${q ? 'center' : 'flex-end'};padding-bottom:${q ? 0 : 130}px"><img src="${ph}" style="position:absolute;inset:0;width:100%;height:100%;${q ? 'width:46%;object-fit:contain;background:#05070b' : 'object-fit:cover'}"><div style="position:absolute;inset:0;background:${q ? 'transparent' : 'linear-gradient(180deg,rgba(0,0,0,.55),rgba(0,0,0,.25) 40%,rgba(0,0,0,.8))'}"></div>${q ? `<div style="position:absolute;left:48%;right:0;top:0;bottom:0;display:flex;flex-direction:column;align-items:center;justify-content:center;font-family:Inter,sans-serif"><div style="font:700 52px Inter;max-width:90%;text-align:center">${t}</div><div style="margin-top:14px;font:400 26px Inter;color:#9aa4b2;max-width:80%;text-align:center">${s || ''}</div><div style="margin-top:36px">${q}</div></div>` : `<div style="position:relative;text-align:center;font-family:Inter,sans-serif"><div style="font:700 84px Inter;letter-spacing:.02em;text-shadow:0 2px 24px #000">${t}</div><div style="margin-top:22px;font:400 36px Inter;color:#dbe3ee;text-shadow:0 2px 16px #000">${s || ''}</div></div>`}<div style="position:absolute;left:24px;bottom:16px;font:400 18px Inter;color:#cfd6e0;text-shadow:0 1px 6px #000">${cr || ''}</div></div>` : `<div style="font:700 78px Inter;letter-spacing:.02em">${t}</div><div style="margin-top:22px;font:400 34px Inter;color:#9aa4b2;max-width:70%;text-align:center">${s || ""}</div>${q ? `<div style="margin-top:50px;padding:26px 44px;border:1px solid #2f6feb;border-radius:14px;background:#0b0f17;font:500 40px 'DejaVu Sans Mono',monospace;color:#e6edf6;max-width:84%;text-align:center;line-height:1.5">${q}</div>` : ""}<div style="margin-top:40px;width:90px;height:4px;background:#2f6feb;border-radius:2px"></div>`; e.style.opacity = 1; }, [title, sub, eq, photo, credit]); },
};
const t0 = Date.now(); const caps = [];
const h = {
  wait: (ms) => p.waitForTimeout(ms),
  async click(x, y) {
    curX = x; curY = y;
    await p.evaluate(([x, y]) => { window.__cur.style.transform = `translate(${x}px,${y}px)`; }, [x, y]);
    await p.waitForTimeout(550);
    await p.mouse.click(x, y); await p.waitForTimeout(250);
  },
  async drag(x1, y1, x2, y2) {
    curX = x2; curY = y2;
    await p.evaluate(([x, y]) => { window.__cur.style.transform = `translate(${x}px,${y}px)`; }, [x1, y1]);
    await p.waitForTimeout(550); await p.mouse.move(x1, y1); await p.mouse.down();
    for (let i = 1; i <= 20; i++) { const x = x1 + (x2 - x1) * i / 20, y = y1 + (y2 - y1) * i / 20;
      await p.mouse.move(x, y); await p.evaluate(([x, y]) => { window.__cur.style.transition = "none"; window.__cur.style.transform = `translate(${x}px,${y}px)`; }, [x, y]); await p.waitForTimeout(40); }
    await p.mouse.up(); await p.evaluate(() => { window.__cur.style.transition = "transform .45s ease"; });
  },
  async move(x, y) { curX = x; curY = y; await p.mouse.move(x, y); }, // keeps the keepalive mouse events where the script put the pointer
  shot: (n) => p.screenshot({ path: `${outDir}/${n}.png` }),
};
await p.goto(S.url ?? "https://bennygodwinm.github.io/AVIDES/app/");
await p.waitForTimeout(S.boot ?? 12000);
const cdp = await ctx.newCDPSession(p);
const raw = `${outDir}/${S.name}.raw.mkv`;
const ff = spawn("ffmpeg", ["-y","-loglevel","error","-use_wallclock_as_timestamps","1","-f","image2pipe","-c:v","mjpeg","-i","-","-vf","fps=30","-c:v","libx264","-preset","ultrafast","-crf","16","-pix_fmt","yuv420p",raw], { stdio: ["pipe","inherit","inherit"] });
let capturing = true; let nF = 0; var curX = 5, curY = 5;
const loop = (async () => { while (capturing) { if (++nF % 3 === 0) await cdp.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: curX, y: curY }); const r = await cdp.send("Page.captureScreenshot", { format: "jpeg", quality: 90, optimizeForSpeed: true }); if (!ff.stdin.write(Buffer.from(r.data, "base64"))) await new Promise(r => ff.stdin.once("drain", r)); } ff.stdin.end(); })();
let nVo = 0, cardOn = false; const start = 0; const t1 = Date.now();
for (const s of S.steps) {
  const a = (Date.now() - t1) / 1000;
  let dur = 0;
  let vo = null; if (s.say) { vo = tts(s.say, nVo++); dur = vo[1]; }
  if (s.title) { await ui.card(p, s.title, s.sub, s.eq ?? (s.tex ? s.tex.map((t) => `<img src="${texImg[t]}" style="display:block;margin:10px auto;max-width:100%;height:auto;zoom:.5">`).join("") : undefined), s.photo ? photoImg[s.photo] : undefined, s.credit); cardOn = true; } else if (cardOn) { await ui.card(p, null); cardOn = false; for (let i = 0; i < 6; i++) { await p.mouse.move(900 + i * 3, 500); await p.waitForTimeout(120); } await p.waitForTimeout(500); }
  await ui.lower(p, s.cap || ""); await ui.ring(p, s.ring);
  if (s.act) await s.act(p, h);
  if (vo) wavs.push([(Date.now() - t1) / 1000 + 0.2, vo[0]]);
  const used = (Date.now() - t1) / 1000 - a - (vo ? 0 : 0); 
  await p.waitForTimeout(Math.max(s.hold ?? 600, (dur + 0.7) * 1000));

}
capturing = false; await loop; await new Promise(r => ff.on("close", r));
await ctx.close(); await b.close();
fs.writeFileSync(`${outDir}/${S.name}.audio.json`, JSON.stringify(wavs));
const f = (t) => { t = Math.max(0, t); const ms = Math.round(t * 1000);
  const z = (n, l = 2) => String(n).padStart(l, "0");
  return `${z(Math.floor(ms / 3600000))}:${z(Math.floor(ms / 60000) % 60)}:${z(Math.floor(ms / 1000) % 60)},${z(ms % 1000, 3)}`; };
fs.writeFileSync(`${outDir}/${S.name}.srt`, caps.map((c, i) => `${i + 1}\n${f(c[0])} --> ${f(c[1])}\n${c[2]}\n`).join("\n"));
fs.writeFileSync(`${outDir}/${S.name}.start`, String(start));
console.log("done", start, caps.length);
