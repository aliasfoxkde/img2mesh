// img2mesh offline app-shell cache.
// Navigation requests are network-first with a cached index.html fallback;
// hashed assets (wasm/js/css) are cache-first because Trunk content-hashes them.
// Verified offline reload in Chromium; WebKit engines may not deliver
// service-worker-cached responses on offline reload (browser limitation).
const SHELL = "img2mesh-shell-v1";

self.addEventListener("install", (event) => {
  event.waitUntil(
    caches.open(SHELL).then((cache) => cache.addAll(["./", "./index.html"]))
  );
  self.skipWaiting();
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((keys) =>
        Promise.all(keys.filter((k) => k !== SHELL).map((k) => caches.delete(k)))
      )
      .then(() => self.clients.claim())
  );
});

self.addEventListener("fetch", (event) => {
  const req = event.request;
  if (req.method !== "GET") return;
  const url = new URL(req.url);
  if (url.origin !== self.location.origin) return;

  if (req.mode === "navigate") {
    event.respondWith(
      fetch(req)
        .then((res) => {
          const clone = res.clone();
          caches.open(SHELL).then((cache) => cache.put("./index.html", clone));
          return res;
        })
        .catch(() => caches.match("./index.html"))
    );
    return;
  }

  event.respondWith(
    caches.match(req).then(
      (cached) =>
        cached ||
        fetch(req).then((res) => {
          if (res.ok && res.type === "basic") {
            const clone = res.clone();
            caches.open(SHELL).then((cache) => cache.put(req, clone));
          }
          return res;
        })
    )
  );
});