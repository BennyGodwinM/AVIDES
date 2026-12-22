import fs from "node:fs";
import { go, PIC, table } from "./lib.mjs";
const N = JSON.parse(fs.readFileSync(new URL("./v22-explainer.narration.json", import.meta.url)));
const scroll = (dy, x = 1100, y = 700) => async (p, h) => { await h.move(x, y); await h.wait(300); for (let i = 0; i < 4; i++) { await p.mouse.wheel(0, dy / 4); await h.wait(150); } await h.wait(1200); await h.move(x + 3, y + 3); };
const overlay = table(["", "Published", "AVIDES", "Gap"], [["Rotor radius", "19.04 ft", "19.00 ft", "-0.2%"], ["Installed power", "12,310 hp", "12,679 hp", "+3.0%"], ["Gross mass", "52,600 lb", "52,600 lb", "input"]]);
export default { name: "v-22-explainer", size: [1920, 1080], url: process.env.AVIDES_URL ?? "https://bennygodwinm.github.io/AVIDES/app/", steps: [
  { title: "Sizing a V-22 Osprey class tiltrotor in AVIDES", sub: "Why hover, not cruise, sets the installed power", ...PIC.v22, say: N["1"] },
  { cap: "Start screen", ring: null, act: async (p, h) => { await h.wait(300); await h.click(1368, 41); await h.wait(3000); }, say: N["2"] },
  { cap: "Configure: Vertical lift", ring: [370, 92, 110, 32], act: go("Vertical lift"), say: N["3"] },
  { cap: "Presets: V-22 Osprey, imperial units", ring: [280, 140, 640, 34], act: async (p, h) => { await h.click(710, 156); await h.wait(2500); await scroll(-1500)(p, h); await h.click(903, 156); await h.wait(1500); await scroll(-1500)(p, h); }, say: N["4"] },
  { title: "Theory: momentum theory", sub: "The rotor as an actuator disk", tex: ["P=\\frac{T}{FM}\\sqrt{\\frac{T}{2\\,\\rho\\,A}}", "\\frac{P}{W}=\\frac{1}{FM}\\sqrt{\\frac{DL}{2\\,\\rho}}"], say: N["5"] },
  { title: "Theory: hot and high", sub: "3,000 ft, ISA + 24 K (about 92 °F)", tex: ["\\frac{\\rho}{\\rho_0}\\approx 0.84\\qquad \\mathrm{lapse}=\\left(\\frac{\\rho}{\\rho_0}\\right)^{0.8}\\approx 0.87\\qquad \\eta_{tr}=0.95"], say: N["6"] },
  { cap: "Power per weight by flight case", ring: [296, 320, 1604, 300], act: async (p, h) => { await h.move(1500, 300); await h.wait(600); }, say: N["7"] },
  { cap: "Hover drives the design", ring: [1100, 570, 800, 200], act: scroll(700), say: N["8"] },
  { title: "Theory: why tilt the rotors", sub: "Edgewise helicopter flight against wing-borne tiltrotor cruise", tex: ["\\mathrm{DL}=\\frac{T}{A}", "\\left(\\frac{L}{D}\\right)_{cruise}\\approx 9.7"], say: N["9"] },
  { cap: "Mass buildup", ring: [304, 570, 790, 200], act: async (p, h) => { await h.move(1500, 300); await h.wait(600); }, say: N["10"] },
  { cap: "Calibration input: gross mass 52,600 lb", ring: [296, 180, 310, 95], act: scroll(-700), say: N["11"] },
  { cap: "Geometry", ring: [304, 800, 1600, 190], act: scroll(700), say: N["12"] },
  { title: "Against published data", sub: "Wikipedia V-22 specifications, as listed in the example file", eq: overlay, ...PIC.v22, say: N["13"] },
  { title: "Blade loading check", sub: "acd vtol: hover C_T/σ 0.185 exceeds 0.15 (blade stall margin); add solidity or lower disk loading", tex: ["\\frac{C_T}{\\sigma}=\\frac{T}{\\rho\\,A\\,(\\Omega R)^{2}\\,\\sigma}"], say: N["14"] },
  { cap: "Tinker: disk loading", ring: [8, 215, 270, 70], act: async (p, h) => { await scroll(-700)(p, h); await h.drag(129, 258, 66, 258); await h.wait(1800); }, say: N["15"] },
  { title: "Where next", sub: "A light airplane, a fighter, a model glider and a tiltrotor", say: N["16"] },
]};
