# Video tutorials

Narrated 4K walkthroughs of the web app (published in `docs/_static/videos/`, page `docs/tutorials/videos.md`).

How it works: `record.mjs` opens the web app in headless Chromium at 1920x1080 CSS px with a device scale factor of 2, grabs
frames through the DevTools protocol (so the output is a real 3840x2160), and runs the steps of a script (`c172.mjs`,
`f16.mjs`, `bixler.mjs`, `v22.mjs`). A step can say a narration line (Piper text-to-speech), show a caption, highlight a
region, show a title card, and act (`go("Diagram")` jumps tab through the command palette; clicks are coordinates).
Steps last as long as their narration. `finish.sh` mixes the audio and encodes the mp4.

```bash
npm i playwright; python3 -m venv tts && tts/bin/pip install piper-tts      # once
# voice: en_US-ryan-high.onnx and .json from huggingface.co/rhasspy/piper-voices
export PIPER_PYTHON=tts/bin/python PIPER_VOICE=voices/en_US-ryan-high.onnx
export AVIDES_URL=http://localhost:8099/     # a local web build (tools/build-web.sh), or leave unset for the deployed app
tools/videos/chain.sh c172 f16 bixler v22    # writes v-<script>/<name>.mp4
```

Gotchas: the egui canvas only repaints on input, so the recorder sends a harmless mouse move every few frames;
the start screen has no command palette (click Continue first); coordinates assume the 1920x1080 layout, so
re-check them after UI changes and watch stills before publishing. Re-record when a screen changes.
