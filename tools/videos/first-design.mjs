// The main tutorial, from blank project to saved report, recorded at 1920x1080.
import fs from "node:fs";
const N = JSON.parse(fs.readFileSync(new URL("./first-design.narration.json", import.meta.url)));
const click = (x, y, wait = 1500) => async (p, h) => { await h.click(x, y); await h.wait(wait); };
const type = (x, y, value) => async (p, h) => {
  await h.click(x, y); await h.wait(600);
  await p.mouse.dblclick(x, y); await h.wait(500);
  await p.keyboard.press("Control+a"); await p.keyboard.type(value, { delay: 220 });
  await h.wait(700); await p.keyboard.press("Enter"); await h.wait(800);
};
const bar = [6, 54, 640, 32];
export default { name: "first-design", size: [1920, 1080], url: process.env.AVIDES_URL ?? "https://bennygodwinm.github.io/AVIDES/app/", steps: [
  { title: "Your first design in AVIDES", sub: "A four-seat light aircraft, from blank project to saved report", say: N.intro },
  { cap: "Start the tutorial", say: N.start },
  { cap: "Start the tutorial", act: click(1062, 146, 2500) },
  { cap: "Six steps, one next button", ring: bar, say: N.bar },
  { cap: "Step 1 of 6: payload and crew", say: N.mission },
  { cap: "Step 1 of 6: payload and crew", act: type(203, 197, "800") },
  { cap: "Step 1 of 6: range", say: N.range },
  { cap: "Step 1 of 6: range", act: type(200, 273, "600") },
  { cap: "Step 1 of 6: check the typical values", ring: [814, 141, 791, 562], say: N.perf },
  { cap: "Step 2 of 6: read the size", say: N.diagram, act: click(1854, 1036, 1500) },
  { cap: "Step 2 of 6: what drives the design", ring: [328, 815, 1278, 195], say: N.drivers },
  { cap: "Step 3 of 6: compare configurations", say: N.config, act: click(1840, 1036, 1500) },
  { cap: "Step 3 of 6: keep or change", say: N.keep },
  { cap: "Step 3 of 6: keep or change", act: click(1813, 1036, 1000) },
  { cap: "Step 4 of 6: optimize", say: N.optimize },
  { cap: "Step 4 of 6: optimize", act: click(1720, 1036, 2500) },
  { cap: "Step 4 of 6: the result", ring: [14, 190, 600, 90], say: N.result },
  { cap: "Step 5 of 6: check the shape", say: N.shape, act: click(1848, 1036, 2000) },
  { cap: "Step 5 of 6: read the warnings", ring: [376, 698, 404, 184], say: N.margin },
  { cap: "Step 6 of 6: save the report", say: N.report, act: click(1848, 1036, 2000) },
  { cap: "Step 6 of 6: save the report", act: click(292, 228, 4000) },
  { cap: "All six steps done", say: N.done, act: click(959, 541, 1500) },
  { title: "Where next", sub: "Two short tutorials: choosing a configuration, and sizing a VTOL", say: N.outro },
]};
