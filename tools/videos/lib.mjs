// Shared step helpers for the walkthrough scripts (1920x1080 CSS px layout).
export const go = (name) => async (p, h) => { await h.click(960, 26); await h.wait(500); await p.keyboard.type(name); await h.wait(500); await p.keyboard.press("Enter"); await h.wait(1500); await p.mouse.move(1500, 900); await h.wait(500); };
export const openExample = (filter) => async (p, h) => {
  await h.click(1117, 635); await p.keyboard.type(filter); await h.wait(900);
  await h.click(1200, 684); await h.wait(2500);
};
export const R = {
  startCard: [460, 83, 483, 248], recent: [460, 349, 483, 70], tutorials: [961, 83, 483, 458], examples: [961, 560, 483, 500],
  tiles: [328, 160, 1345, 115], diagram: [328, 245, 1345, 480], explain: [328, 745, 1345, 290], leftPanel: [8, 100, 296, 950],
};
