# Web journeys

Browser (WASM) smoke tests that drive the app like an iPad user. See `journeys.mjs` for what is checked.

    tools/build-web.sh web-dist && (cd web-dist && python3 -m http.server 8099 &)
    NODE_PATH=$(npm root -g) node tools/web-journeys/journeys.mjs --url http://localhost:8099/ --out shots

Defaults to the live site. `--engine webkit` needs `npx playwright install webkit`. CI: `.github/workflows/web-journeys.yml`.
The app is one canvas with no DOM, so look at the screenshots too; they are uploaded as CI artifacts.
