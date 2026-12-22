# Video tutorials

Narrated explainers of the web app (published at 1080p in `docs/_static/videos/`, page `docs/tutorials/videos.md`):
the main tutorial (`first-design.mjs`) and four case studies (Cessna 172, F-16, Bixler 2, V-22) that stop at each screen
for the theory behind it. Record the main one with `node record.mjs first-design.mjs <outdir>` and then
`./finish.sh <outdir> first-design`.

How it works: `record.mjs` opens the web app in headless Chromium at 1920x1080 CSS px with a device scale factor of 2,
grabs frames through the DevTools protocol (a real 3840x2160), and runs the steps of a script (`<name>-explainer.mjs`).
A step can narrate a line, show a lower-third caption, highlight a region (`ring`), act on the app (`go("Diagram")` jumps
tab through the command palette; clicks are coordinates; `h.move` keeps the pointer where scrolling needs it), or show a
full-screen card: a title, a `photo` with its `credit`, LaTeX equations (`tex`, rendered by `tex2png.py` with matplotlib's
Computer Modern mathtext) or an HTML table (`eq`). The narration of each video is in `<name>-explainer.narration.json`.
Steps last as long as their narration. `finish.sh` mixes the audio and encodes the 4K mp4 plus a 1080p copy.

Voice: Kokoro (Apache-2.0, CPU only), voice `bm_george`. Narration is rendered up front by `tts_kokoro.py` and cached by
text, so a retake only renders the lines that changed.

```bash
python3 -m venv k && k/bin/pip install kokoro-onnx soundfile matplotlib       # once
# model files from github.com/thewh1teagle/kokoro-onnx releases (model-files-v1.0): kokoro-v1.0.onnx, voices-v1.0.bin
export KOKORO_PY=k/bin/python KOKORO_MODEL=kokoro-v1.0.onnx KOKORO_VOICES=voices-v1.0.bin TEX_PY=k/bin/python
export AVIDES_URL=http://localhost:8099/     # a local web build (tools/build-web.sh), or leave unset for the deployed app
tools/videos/chain.sh c172 f16 bixler v22    # writes v-<name>/<video>.mp4
```

Photos are in `pics/` (Wikimedia Commons; credits are shown on screen). Gotchas: the egui canvas only repaints on input, so
the recorder sends a harmless mouse move every few frames; scrolling needs the pointer over the scroll area (move with
`h.move`, then send small wheel ticks); the start screen has no command palette (click Continue first); coordinates assume
the 1920x1080 layout, so re-check them after UI changes and watch stills before publishing. Narration facts must come from
`docs/about/benchmarks.md` or from what is visible on screen.
