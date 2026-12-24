# How fast can a share link open?

There are three ways to reach the original.

1. **In the browser.** The [link builder](https://sharing.sh/) registers a [service worker](../assets/redirect.js) that contains the [link parser](../links/link.blood) as WebAssembly. It [answers the next click with a redirect](https://developer.mozilla.org/en-US/docs/Web/API/Response/redirect_static), also for a link the browser has never seen and also when sharing.sh is down.
2. **From the browser's cache.** Without the service worker, a browser can reuse a redirect for a day. The answer is private and varies by `User-Agent`.
3. **From the server.** A first click pays for a connection and a round trip. The server parses the path and returns an empty 307. It never waits for a post, a translation or a database.

Links from the Reddit, SoundCloud and TikTok apps are the exception. The server has to follow one redirect to learn where they go.

The builder keeps the author in X links, because `x.com/jack/status/20` opens directly while `x.com/i/status/20` redirects once more. Phones go straight to the mobile address of a site that would send them there anyway, such as YouTube.

## Keeping the service worker up to date

`redirect.js` imports [parser.js](../assets/parser.js), which imports `parser.wasm.js`, written by the build. After every click the worker asks the browser to check these files in the background. A changed parser is tried first and then answers the next click. If it does not run, the old one stays. A visitor never has to open the homepage again, and there is no version number to raise.

The worker has to ask, because Chrome skips its own check when a redirect leaves the site. Left alone it checks once a day.

A browser that cannot run the parser, such as Safari before 16.4, gets no service worker. The builder then asks the server.

The parser is about 80 KB to download. Clearing site data removes the service worker. It leaves the homepage and everything it cannot parse to the server. It also receives links that people share from other apps, so that their text stays on the device.

[tests/returning.test.mjs](../tests/returning.test.mjs) checks all of this in headless Chrome.

## Measuring

This opens a link five times with a new connection each and prints the time until the redirect arrives.

```sh
for i in 1 2 3 4 5; do
  curl -so /dev/null -w 'connected %{time_appconnect}s, redirect %{time_starttransfer}s\n' https://sharing.sh/x/jack/20
done
```

About half of it is the connection. To include redirects at the destination, compare the time to the first byte of the final page.

```sh
for path in x/20 x/jack/20; do
  curl -sSL -o /dev/null -w '%{url_effective}  %{num_redirects} redirects  %{time_starttransfer}s\n' "https://sharing.sh/$path"
done
```
