// Keeps the page working without a connection.
//
// All files of one version are fetched together and used together, so a new page
// can never end up with an old interpreter. `build.sh` sets the version.
const VERSION = '2027.01.02-917f4be';
const PREFIX = 'ratify-'; // other apps on this domain share the cache storage
const FILES = ['./', 'index.html', 'worker.js', 'ratify.wasm', 'manifest.json', 'icon.svg', 'icon-192.png', 'icon-512.png'];

self.addEventListener('install', event => {
  const files = FILES.map(file => new Request(file, { cache: 'reload' }));
  event.waitUntil(caches.open(PREFIX + VERSION).then(cache => cache.addAll(files)).then(() => self.skipWaiting()));
});

self.addEventListener('activate', event => {
  const isOld = name => name.startsWith(PREFIX) && name !== PREFIX + VERSION;
  event.waitUntil(
    caches.keys().then(names => Promise.all(names.filter(isOld).map(name => caches.delete(name))))
      .then(() => self.clients.claim())
  );
});

self.addEventListener('fetch', event => {
  const { request } = event;
  if (request.method !== 'GET' || new URL(request.url).origin !== self.location.origin) return;
  // "Check for update" and "Reload" in About ask for what is online, with `?online`.
  // `request.cache` can't tell, since browsers set that for ordinary files too.
  if (new URL(request.url).search === '?online') return;
  event.respondWith(
    caches.open(PREFIX + VERSION)
      .then(cache => cache.match(request, { ignoreSearch: true }))
      .then(saved => saved || fetch(request))
  );
});
