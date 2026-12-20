"""Render narration with Kokoro (Apache-2.0, CPU). Usage: tts_kokoro.py jobs.json
jobs.json = [[text, out.wav], ...]. Env: KOKORO_MODEL, KOKORO_VOICES, KOKORO_VOICE (default bm_george), KOKORO_SPEED (0.95)."""
import json, os, sys
import soundfile as sf
from kokoro_onnx import Kokoro
k = Kokoro(os.environ.get("KOKORO_MODEL", "kokoro-v1.0.onnx"), os.environ.get("KOKORO_VOICES", "voices-v1.0.bin"))
voice = os.environ.get("KOKORO_VOICE", "bm_george")
lang = "en-gb" if voice.startswith("b") else "en-us"
import shutil
for text, out, cache in json.load(open(sys.argv[1])):
    if os.path.exists(cache):
        shutil.copyfile(cache, out); continue
    s, sr = k.create(text, voice=voice, speed=float(os.environ.get("KOKORO_SPEED", "0.95")), lang=lang)
    sf.write(cache, s, sr); shutil.copyfile(cache, out)
