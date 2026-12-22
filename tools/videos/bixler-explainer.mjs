import fs from "node:fs";
import { go, R } from "./lib.mjs";
const N = JSON.parse(fs.readFileSync(new URL("./bixler-explainer.narration.json", import.meta.url)));
const scroll = (dy, x = 1000, y = 850) => async (p, h) => { await h.move(x, y); await h.wait(300); for (let i = 0; i < 4; i++) { await p.mouse.wheel(0, dy / 4); await h.wait(150); } await h.wait(1200); await h.move(x + 3, y + 3); };
const wheel = (dy, y = 600) => scroll(dy, 800, y);
export default { name: "bixler-2-explainer", size: [1920, 1080], url: process.env.AVIDES_URL ?? "https://bennygodwinm.github.io/AVIDES/app/", steps: [
  { title: "Sizing a Bixler 2 class glider in AVIDES", sub: "The same method at one kilogram, and how to read a result built on placeholders", say: N["1"] },
  { cap: "Examples: Bixler", ring: R.examples, act: async (p, h) => { await h.click(1117, 635); await p.keyboard.type("Bixler"); await h.wait(900); }, say: N["2"].split(" It is in S I")[0] },
  { cap: "Published or placeholder", ring: [976, 655, 452, 60], say: N["3"] },
  { cap: "Opening the example", ring: null, act: async (p, h) => { await h.click(1200, 745); await h.wait(2500); }, say: "It is in S I" + N["2"].split(" It is in S I")[1] },
  { cap: "Define: payload and mission", ring: [24, 515, 1530, 470], act: async (p, h) => { await go("Editor")(p, h); await wheel(700)(p, h); }, say: N["4"].split(" The constraints are")[0] },
  { cap: "Define: constraints", ring: [24, 510, 1560, 190], act: wheel(560), say: "The constraints are" + N["4"].split(" The constraints are")[1] },
  { title: "Theory: same equations, small scale", sub: "The stall limit does not know how big the airplane is", tex: ["\\frac{W}{S}\\leq\\frac{1}{2}\\,\\rho\\,V_s^{2}\\,C_{L_{max}}=\\frac{1}{2}(1.225)(7)^{2}(1.4)\\approx 42\\ \\mathrm{N/m^{2}}"], say: N["5"] },
  { title: "Theory: low Reynolds number", sub: "What changes at this scale is the aerodynamics", tex: ["Re=\\frac{V\\,c}{\\nu}\\approx\\frac{(13)(0.19)}{1.46\\times 10^{-5}}\\approx 1.7\\times 10^{5}"], say: N["6"] },
  { cap: "Constraint diagram", ring: [328, 280, 1345, 430], act: go("Diagram"), say: N["7"] },
  { cap: "Explain this design", ring: [328, 745, 1345, 270], act: scroll(300), say: N["8"].split(" The ranked levers")[0] },
  { cap: "Explain this design: the ranked levers", ring: [328, 130, 1345, 880], act: scroll(900), say: "The ranked levers" + N["8"].split(" The ranked levers")[1] },
  { cap: "Overview: the answer", ring: [328, 190, 1345, 160], act: go("Overview"), say: N["9"] },
  { cap: "Weight buildup", ring: [328, 240, 1345, 300], act: go("Buildup"), say: N["10"] },
  { cap: "Optimizer: multipliers", ring: [376, 150, 700, 32], act: async (p, h) => { await go("Optimizer")(p, h); await h.click(1858, 26); await h.wait(3500); }, say: N["11"] },
  { cap: "Configuration builder", ring: null, act: async (p, h) => { await go("Configuration builder")(p, h); await h.drag(900, 420, 1100, 380); await h.wait(800); await h.drag(1100, 380, 850, 440); }, say: N["12"] },
  { cap: "Tinker: landing CLmax", ring: R.leftPanel, act: async (p, h) => { await go("Overview")(p, h); await h.drag(53, 960, 61, 960); await h.wait(1500); }, say: N["13"] },
  { cap: "Honest limits", ring: null, say: N["14"] },
  { cap: "Deliver: full design report", ring: [16, 236, 372, 62], act: go("Reports"), say: N["15"] },
  { title: "Where next", sub: "The V-22 walkthrough: rotors instead of wings", say: N["16"] },
]};
