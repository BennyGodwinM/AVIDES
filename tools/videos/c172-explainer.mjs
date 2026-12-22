import fs from "node:fs";
import { go, openExample, R, PIC, table } from "./lib.mjs";
const N = JSON.parse(fs.readFileSync(new URL("./c172-explainer.narration.json", import.meta.url)));
const scroll = (dy, x = 1000, y = 850) => async (p, h) => { await h.move(x, y); await h.wait(300); for (let i = 0; i < 4; i++) { await p.mouse.wheel(0, dy / 4); await h.wait(150); } await h.wait(1200); await h.move(x + 3, y + 3); };
const wheel = (dy, y = 600) => scroll(dy, 800, y);
const overlay = table(["", "Published", "AVIDES", "Gap"], [["Takeoff weight", "2550 lb", "2437 lb", "-4.4%"], ["Empty weight", "1680 lb", "1537 lb", "-8.5%"], ["Wing area", "174 ft²", "156 ft²", "-10.2%"], ["Power", "180 hp", "189 hp", "+4.8%"], ["Fuel", "318 lb", "341 lb", "+7.1%"]]);
export default { name: "cessna-172-explainer", size: [1920, 1080], url: process.env.AVIDES_URL ?? "https://bennygodwinm.github.io/AVIDES/app/", steps: [
  { title: "Sizing a Cessna 172 in AVIDES", sub: "Requirements to a sized design, with the theory behind each screen", ...PIC.c172, say: N["1"] },
  { cap: "Start screen", ring: [460, 83, 483, 336], say: N["2"] },
  { cap: "Examples: Cessna", ring: R.examples, act: async (p, h) => { await h.click(1117, 635); await p.keyboard.type("Cessna"); await h.wait(900); }, say: N["3"].split(" Its header")[0] },
  { cap: "Opening the example", ring: null, act: async (p, h) => { await h.click(1200, 745); await h.wait(2500); }, say: "Its header" + N["3"].split(" Its header")[1] },
  { cap: "The six design stages", ring: [8, 56, 640, 30], say: N["4"] },
  { cap: "Define: Editor, mission and payload", ring: null, act: async (p, h) => { await go("Editor")(p, h); await wheel(700)(p, h); }, say: N["5"].split(". The takeoff ground roll")[0] + "." },
  { cap: "Requirements, all published", ring: [24, 450, 1560, 260], act: wheel(700), say: "The takeoff ground roll" + N["5"].split("The takeoff ground roll")[1] },
  { cap: "Technology factors: class defaults", ring: [24, 330, 560, 200], act: wheel(-700), say: N["6"] },
  { title: "Theory: the master equation", sub: "Constraint analysis, Mattingly's form", tex: ["\\frac{P}{W}=\\frac{V}{\\eta}\\frac{\\beta}{\\alpha}\\left[\\frac{q}{w}\\left(K_1\\left(\\frac{n\\,w}{q}\\right)^2+K_2\\frac{n\\,w}{q}+C_{D0}\\right)+\\frac{P_s}{V}\\right]", "w=\\beta\\,\\frac{W}{S}"], say: N["7"] },
  { title: "Theory: cruise and stall", sub: "Two cases to know by heart", tex: ["\\left(\\frac{T}{W}\\right)_{cruise}=\\frac{q\\,C_{D0}}{W/S}+\\frac{K_1\\,(W/S)}{q}", "\\frac{W}{S}\\leq\\frac{1}{2}\\,\\rho\\,V_s^{2}\\,C_{L_{max}}"], say: N["8"] },
  { cap: "Constraint diagram", ring: [328, 280, 1345, 430], act: go("Diagram"), say: N["9"] },
  { cap: "Design point: W/S 15.6 psf", ring: [1555, 385, 120, 90], say: N["10"] },
  { cap: "Explain this design", ring: [328, 745, 1345, 270], act: scroll(420), say: N["11"] },
  { title: "Theory: weight closure", sub: "Takeoff weight on both sides of its own equation", tex: ["W_0=\\frac{W_{payload}}{1-f_{fuel}-f_{fixed}-\\frac{c_w\\,g}{W/S}-\\frac{P/W}{(P/W)_{eng}}}", "\\frac{W_{end}}{W_{start}}=\\exp\\left[-\\frac{R\\,c}{V\\,(L/D)}\\right]"], say: N["12"] },
  { cap: "Overview: the answer", ring: [328, 190, 1345, 160], act: go("Overview"), say: N["13"] },
  { cap: "Weight buildup and static stability", ring: [328, 240, 1345, 640], act: go("Buildup"), say: N["14"] },
  { cap: "Optimize: native solver, no Python", ring: [376, 150, 700, 32], act: async (p, h) => { await go("Optimizer")(p, h); await h.click(1858, 26); await h.wait(3500); }, say: N["15"] },
  { title: "Theory: Lagrange multipliers", sub: "Each multiplier is the pounds saved per unit relaxation of that constraint", tex: ["\\nabla f+\\sum_i \\lambda_i\\,\\nabla g_i=0", "\\lambda_i=-\\frac{\\partial W_0}{\\partial b_i}"], say: N["16"].split(" The table lists")[0] },
  { cap: "Constraints and multipliers", ring: [380, 845, 700, 150], act: async (p, h) => { await p.mouse.move(1500, 900); await h.wait(500); }, say: "The table lists" + N["16"].split(" The table lists")[1] },
  { title: "Against published data", sub: "Cessna 172S Skyhawk SP: Textron and Plane & Pilot", eq: overlay, ...PIC.c172, say: N["17"] },
  { cap: "Reading the gaps: the stall line", ring: [1585, 280, 60, 420], act: async (p, h) => { await go("Diagram")(p, h); await scroll(-1500)(p, h); }, say: N["18"] },
  { cap: "Configuration builder", ring: null, act: async (p, h) => { await go("Configuration builder")(p, h); await h.drag(900, 420, 1100, 380); await h.wait(800); await h.drag(1100, 380, 850, 440); }, say: N["19"] },
  { cap: "Tinker: landing CLmax", ring: R.leftPanel, act: async (p, h) => { await go("Overview")(p, h); await h.drag(85, 960, 128, 960); await h.wait(1500); }, say: N["20"] },
  { cap: "Deliver: full design report", ring: [16, 236, 372, 62], act: go("Reports"), say: N["21"] },
  { title: "Where next", sub: "Requirements, constraints, weight closure, optimization, configuration, report", say: N["22"] },
]};
