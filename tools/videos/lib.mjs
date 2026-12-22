// Shared step helpers for the walkthrough scripts (1920x1080 CSS px layout).
export const go = (name) => async (p, h) => { await h.click(960, 26); await h.wait(500); await p.keyboard.type(name); await h.wait(500); await p.keyboard.press("Enter"); await h.wait(1500); await h.move(1500, 900); await h.wait(500); };
export const openExample = (filter) => async (p, h) => {
  await h.click(1117, 635); await p.keyboard.type(filter); await h.wait(900);
  await h.click(1200, 745); await h.wait(2500);
};
export const R = {
  startCard: [460, 83, 483, 248], recent: [460, 349, 483, 70], tutorials: [961, 83, 483, 458], examples: [961, 560, 483, 500],
  tiles: [328, 160, 1345, 115], diagram: [328, 245, 1345, 480], explain: [328, 745, 1345, 290], leftPanel: [8, 100, 296, 950],
};

// Photos (freely licensed, from Wikimedia Commons) and the comparison-table card shared by the walkthroughs.
const here = new URL("./pics/", import.meta.url).pathname;
export const PIC = {
  c172: { photo: here + "cessna-172.jpg", credit: "Photo: Eddie Maloney, CC BY-SA 2.0, via Wikimedia Commons" },
  f16: { photo: here + "f-16.jpg", credit: "Photo: SMSgt John P. Rohrer, US Air Force, public domain" },
  v22: { photo: here + "v-22.jpg", credit: "Photo: Staff Sgt. Markus Maier, US Air Force (CV-22), public domain" },
};
const TD = "padding:9px 20px;border-bottom:1px solid #243049;text-align:right";
export const table = (head, rows) => `<table style="font:500 28px 'DejaVu Sans',sans-serif;border-collapse:collapse;color:#e6edf6"><tr style="color:#9aa4b2">${head.map((h, i) => `<td style="${TD};${i ? "" : "text-align:left"}">${h}</td>`).join("")}</tr>`
  + rows.map((r) => `<tr>${r.map((c, i) => `<td style="${TD};${i ? "" : "text-align:left"}${i === r.length - 1 ? ";color:#9fd6a8" : ""}">${c}</td>`).join("")}</tr>`).join("") + `</table>`;
