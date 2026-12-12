// Service worker del panel. No guarda el panel en caché (siempre se pide al PC, así cada cambio se ve al momento):
// solo guarda la página «Sin conexión», que se enseña si el PC no responde (cable quitado, PC apagado…).
const CACHE = "phone-deck-v1";
const OFFLINE = "/sin-conexion.html";

self.addEventListener("install", (e) => {
  e.waitUntil(caches.open(CACHE).then((c) => c.addAll([OFFLINE, "/iconos/icono-192.png"])).then(() => self.skipWaiting()));
});

self.addEventListener("activate", (e) => {
  e.waitUntil(
    caches.keys()
      .then((ks) => Promise.all(ks.filter((k) => k !== CACHE).map((k) => caches.delete(k))))
      .then(() => self.clients.claim())
  );
});

self.addEventListener("fetch", (e) => {
  if (e.request.mode !== "navigate") return; // el resto va directo a la red
  e.respondWith(fetch(e.request).catch(() => caches.match(OFFLINE)));
});
