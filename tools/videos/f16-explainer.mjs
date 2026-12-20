import fs from "node:fs";
import { go, R, PIC, table } from "./lib.mjs";
const N = JSON.parse(fs.readFileSync(new URL("./f16-explainer.narration.json", import.meta.url)));
const scroll = (dy, x = 1000, y = 850) => async (p, h) => { await h.move(x, y); await h.wait(300); for (let i = 0; i < 4; i++) { await p.mouse.wheel(0, dy / 4); await h.wait(150); } await h.wait(1200); await h.move(x + 3, y + 3); };
const wheel = (dy, y = 600) => scroll(dy, 800, y);
const overlay = table(["", "Published", "AVIDES", "Gap"], [["Takeoff weight", "23810 lb", "23570 lb", "-1.0%"], ["Empty weight", "15586 lb", "15243 lb", "-2.2%"], ["Wing area", "300 ft²", "272 ft²", "-9.4%"], ["Thrust", "23830 lbf", "26538 lbf", "+11.4%"], ["Fuel", "not compared", "", ""]]);
export default { name: "f-16-explainer", size: [1920, 1080], url: process.env.AVIDES_URL ?? "https://bennygodwinm.github.io/AVIDES/app/", steps: [
  { title: "Sizing an F-16 class fighter in AVIDES", sub: "A supersonic fighter from its requirements, with the theory behind each screen", ...PIC.f16, say: N["1"] },
  { cap: "Examples: F-16", ring: R.examples, act: async (p, h) => { await h.click(1117, 635); await p.keyboard.type("F-16"); await h.wait(900); }, say: N["2"].split(" It is in US units")[0] },
  { cap: "Opening the example", ring: null, act: async (p, h) => { await h.click(1200, 684); await h.wait(2500); }, say: "It is in US units" + N["2"].split(" It is in US units")[1] },
  { cap: "Define: five constraints", ring: [24, 500, 1560, 240], act: async (p, h) => { await go("Editor")(p, h); await wheel(1400)(p, h); }, say: N["3"].split(" The mission is")[0] },
  { cap: "Define: mission and payload", ring: [24, 515, 1530, 470], act: wheel(-700), say: "The mission is" + N["3"].split(" The mission is")[1] },
  { cap: "Published or assumed", ring: null, say: N["4"] },
  { title: "Theory: the full master equation", sub: "Every term, with thrust lapse and load factor", tex: ["\\frac{T_{SL}}{W_{TO}}=\\frac{\\beta}{\\alpha}\\left[\\frac{q}{w}\\left(K_1\\left(\\frac{n\\,w}{q}\\right)^2+K_2\\frac{n\\,w}{q}+C_{D0}+C_{DR}\\right)+\\frac{P_s}{V}\\right]", "w=\\beta\\,\\frac{W_{TO}}{S}"], say: N["5"] },
  { title: "Theory: the Mach 2 dash", sub: "Parasite drag dominates at high dynamic pressure", tex: ["\\left(\\frac{T}{W}\\right)_{dash}\\approx\\frac{\\beta}{\\alpha}\\,\\frac{q\\,C_{D0}}{W/S}"], say: N["6"] },
  { cap: "Constraint diagram", ring: [328, 280, 1345, 430], act: go("Diagram"), say: N["7"] },
  { title: "Theory: the landing roll", sub: "No amount of thrust moves this line", tex: ["V_{TD}=\\sqrt{2\\,a\\,g\\,S_L}\\qquad V_{stall}=\\frac{V_{TD}}{1.15}", "\\frac{W}{S}\\leq\\frac{1}{2}\\,\\rho\\,V_{stall}^{2}\\,\\frac{C_{L_{max},L}}{\\beta}"], say: N["8"] },
  { cap: "Design point: W/S 86.7 psf, T/W 1.13", ring: [1555, 497, 120, 90], act: go("Diagram"), say: N["9"] },
  { cap: "Explain this design: the dash and the landing roll", ring: [328, 745, 1345, 270], act: scroll(300), say: N["10"].split(" The takeoff roll is the one")[0] },
  { cap: "Explain this design: takeoff and turn", ring: [328, 130, 1345, 880], act: scroll(450), say: "The takeoff roll is the one" + N["10"].split(" The takeoff roll is the one")[1] },
  { title: "Theory: empty weight", sub: "Raymer's statistical fit for jet fighters, Table 3.1", tex: ["\\frac{W_E}{W_0}=A\\,W_0^{\\,C}"], say: N["11"] },
  { cap: "Overview: the answer", ring: [328, 190, 1345, 160], act: go("Overview"), say: N["12"] },
  { cap: "Weight buildup and static stability", ring: [328, 240, 1345, 640], act: go("Buildup"), say: N["13"] },
  { cap: "Optimizer: multipliers", ring: [376, 555, 720, 200], act: async (p, h) => { await go("Optimizer")(p, h); await h.click(1858, 26); await h.wait(3500); await scroll(300, 1100, 700)(p, h); }, say: N["14"] },
  { title: "Against published data", sub: "F-16A: Roskam Part I Table 2.11, NASA, Pratt & Whitney", eq: overlay, ...PIC.f16, say: N["15"] },
  { cap: "Reading the gaps", ring: [24, 500, 1560, 240], act: async (p, h) => { await go("Editor")(p, h); await wheel(-4000)(p, h); await wheel(1400)(p, h); }, say: N["16"] },
  { cap: "Configuration builder", ring: null, act: async (p, h) => { await go("Configuration builder")(p, h); await h.drag(1000, 400, 1250, 360); await h.wait(800); await h.drag(1250, 360, 950, 430); }, say: N["17"] },
  { cap: "Specific excess power", ring: [16, 320, 1890, 390], act: async (p, h) => { await go("Performance")(p, h); await scroll(560, 1400, 700)(p, h); }, say: N["18"] },
  { cap: "Payload-range", ring: [16, 190, 1890, 520], act: scroll(-700, 1400, 700), say: N["19"] },
  { cap: "Deliver: full design report", ring: [16, 236, 372, 62], act: go("Reports"), say: N["20"] },
  { title: "Where next", sub: "The same method at one kilogram: the Bixler walkthrough", say: N["21"] },
]};
