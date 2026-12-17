// AVIDES offline support: cache the app shell and the wasm the first time it loads, then serve
// from the cache (updating it in the background). A new deploy therefore shows up on the next
// visit. The cache name carries the build stamp so old files are dropped.
const CACHE = "avides-__BUILD__";
self.addEventListener("install", (e) => {
  self.skipWaiting();
  e.waitUntil(
    caches.open(CACHE).then((c) =>
      c.addAll(["./", "index.html", "acd-ui.js", "acd-ui_bg.wasm", "crypto-worker.js", "crypto.js", "crypto_bg.wasm", "manifest.webmanifest", "favicon-32.png", "apple-touch-icon.png", "avides-stacked-dark.png"])
    )
  );
});
self.addEventListener("activate", (e) => {
  e.waitUntil(
    caches.keys().then((ks) => Promise.all(ks.filter((k) => k !== CACHE).map((k) => caches.delete(k)))).then(() => self.clients.claim())
  );
});
self.addEventListener("fetch", (e) => {
  const req = e.request;
  if (req.method !== "GET" || new URL(req.url).origin !== self.location.origin) return;
  // The deploy marker must always come from the network, or an open tab would never see a new build.
  if (new URL(req.url).pathname.endsWith("/version.json")) return;
  e.respondWith(
    caches.open(CACHE).then(async (c) => {
      const hit = await c.match(req, { ignoreSearch: true });
      const net = fetch(req)
        .then((r) => {
          if (r && r.ok) c.put(req, r.clone());
          return r;
        })
        .catch(() => hit);
      return hit || net;
    })
  );
});
