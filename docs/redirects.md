# How fast can a share link open?

## First click from chat

The link builder keeps the author in X links. `/x/jack/20` opens `https://x.com/jack/status/20` directly. If you paste a URL like `x.com/i/status/20`, there's no handle to keep. X usually adds it in a second redirect. Discord's preview title can skip that step because the preview already includes the author.

YouTube usually redirects phone browsers from `www.youtube.com` to `m.youtube.com`. We send Android and iOS browsers that identify themselves to the mobile site directly. Other browsers get `www.youtube.com`. Both keep the timestamp, playlist, position and highlighted comment. The Discord player URL stays the same.

## Three ways to reach the original

1. **Local routing.** Visiting the Cloudflare link builder loads the [Rust parser](../links/src/lib.rs) as WebAssembly. The page saves a copy in Cache Storage and registers a [service worker](../assets/redirect.js). On the next navigation it can [return a redirect](https://developer.mozilla.org/en-US/docs/Web/API/Response/redirect_static) for a link the browser has never seen. This works even if sharing.sh is down. Opening the destination still requires the original site.
2. **Browser cache.** Without the service worker, the browser can reuse a previous HTTP 307 for the same URL for up to a day. The response is private and varies by User-Agent. Reloads and separate browser profiles may still hit the server.
3. **Server.** A first-time visitor usually pays for a connection and a round trip. The Worker or standalone Rust server parses the path and returns an empty 307. It never waits for a post, a translation or a database lookup.

Reddit, SoundCloud and TikTok app links need one upstream redirect before the destination is known. The server caches only successful public destinations for five minutes and applies language and timestamp choices separately for each visitor.

The service worker handles GET navigations on the share origin. It leaves the homepage, API requests and media requests alone. If the parser is missing or can't handle a link, the server takes over. Chat crawlers get uncached responses, including when a failed lookup falls back to a redirect.

The trade-off is an earlier download of the same parser the builder uses to shorten links, about 33 KiB gzipped. With Data Saver enabled it waits until you shorten a link. The service worker stores the parser only. The browser manages its own HTTP cache and history. Clearing site data removes local routing. The standalone server uses the HTTP cache and server paths. On both installations a service worker also handles incoming shares from other apps.

## Measuring the redirect

To include the time spent following redirects at X, run each link in a fresh curl process. The last column measures seconds until the first byte of the final response. It excludes rendering and app startup.

```sh
for path in x/20 x/jack/20; do
  curl -sSL -o /dev/null -w '%{url_effective}  %{num_redirects} redirects  %{time_starttransfer}s\n' "https://sharing.sh/$path"
done
```

Run the following from the repository root. The first two commands use curl and stop before going to the destination. They check the status and destination of each response.

```sh
python3 scripts/measure-redirects.py
python3 scripts/measure-redirects.py --http3
npm run build
node scripts/measure-worker.js
```

The network test rotates through six links. It measures time to first byte with a new curl process per request, then with one connection reused after a warm-up. System DNS caches may already be warm. The HTTP/3 test requires a build of curl with QUIC support.

The local test measures a production build inside workerd. Pass two module directories to compare revisions in alternating order. Each sample averages 1,200 requests, including request construction, handler execution and a status and Location check. It discards five warm-up batches and reports the median of 31 batches. This measures local throughput. It excludes DNS, TLS, Cloudflare routing and destination loading.

To check local routing, serve the Cloudflare build on localhost, open the homepage in a fresh browser profile and wait for the service worker to activate. Stop the local server. In a new tab in that profile, open a previously unvisited share path on the same origin. The original site should load. Browser checks for service worker updates can still occur in the background.
