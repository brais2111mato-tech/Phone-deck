// La app guarda su propia «carcasa» en el móvil: se abre aunque no haya internet (o GitHub no cargue, p. ej. en China).
// Siempre enseña la copia guardada al momento y, de fondo, baja la nueva si la hay (se verá la próxima vez).
const CACHE = "phone-deck-app-v3";
const ARCHIVOS = ["./", "manifest.webmanifest", "inter.woff2", "iconos/icono-192.png", "iconos/icono-512.png", "iconos/icono-mascara-512.png"];

self.addEventListener("install", (e) => {
  e.waitUntil(caches.open(CACHE).then((c) => c.addAll(ARCHIVOS)).then(() => self.skipWaiting()));
});
self.addEventListener("activate", (e) => {
  e.waitUntil(caches.keys().then((ks) => Promise.all(ks.filter((k) => k !== CACHE).map((k) => caches.delete(k)))).then(() => self.clients.claim()));
});
self.addEventListener("fetch", (e) => {
  const url = new URL(e.request.url);
  if (e.request.method !== "GET" || url.origin !== location.origin) return; // lo del PC va directo
  const clave = e.request.mode === "navigate" ? "./" : e.request;
  e.respondWith(
    caches.open(CACHE).then(async (c) => {
      const guardada = await c.match(clave, { ignoreSearch: true });
      const nueva = fetch(e.request).then((r) => { if (r.ok) c.put(clave, r.clone()); return r; }).catch(() => null);
      return guardada || (await nueva) || new Response("Sin conexión", { status: 503 });
    })
  );
});
