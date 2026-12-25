# Self-hosting with Docker or Blood

The standalone server includes the website, the previews and the cards. For Cloudflare, see the [Workers guide](cloudflare.md).

## Start the server

Run one of these commands in the repository root.

| Runtime | Command |
| --- | --- |
| Docker Compose | `docker compose up -d --build` |
| [Blood](https://github.com/anomalyco/blood) 0.0.23 and Clang | `sh build.sh && blood build server.main --opt z --lto full -o build/server && ./build/server` |

Blood builds for x86-64-v3 processors (most since 2013) and 64-bit Arm. Its TLS client is young and has not been audited. It only reads public pages here.

Open [localhost:8080](http://127.0.0.1:8080). The server keeps up to 1,024 previews and cards in memory and runs at least 32 lookups at once. It listens once for every four processor cores, up to eight times, and answers clicks without a lookup. An expired preview is still served for an hour while the server fetches a new one. When all lookups are busy, chat apps get the original link without a preview.

## Use your own domain

Point your domain at the host. Replace `share.example` in both examples with your domain. Set `PUBLIC_ORIGIN` when you start the server.

```sh
PUBLIC_ORIGIN=https://share.example docker compose up -d --build
```

With Caddy on the same host, add this block to your Caddyfile.

```caddyfile
share.example {
    reverse_proxy 127.0.0.1:8080
}
```

Your proxy must preserve the path, query string and `User-Agent`. Disable shared caching for post URLs so browsers get redirects and chat crawlers get previews. Enable HTTPS and set request limits at the proxy.

## Settings

| Environment variable | Default | Effect |
| --- | --- | --- |
| `PUBLIC_ORIGIN` | Unset | Your public URL without a path. Used for metadata, GitHub preview images, API examples and short Instagram gallery links. Without it GitHub code previews use text. |
| `PORT` | `8080` | Docker Compose publishes this port on the host's loopback interface. |
| `BIND` | `127.0.0.1:8080` | The server listens here. The container uses `0.0.0.0:8080` internally. |
| `ASSETS` | `assets` | The folder with the website. |
| `RES_OPTIONS` | `timeout:1 attempts:2` in the container | Limits [how long the system looks for a site's address](https://man7.org/linux/man-pages/man5/resolv.conf.5.html). Without it, crawlers can wait ten seconds while your name server is down. |

The standalone server reads public X pages, which have the text, one picture and quoted posts, but no video. The [Cloudflare deployment](cloudflare.md) runs X’s embed widget in a browser to get playable media. A normal click skips these lookups on both servers.

Blood's HTTP server refuses an address with a raw `[`, `]`, `|`, `{`, `}` or a stray `%`. This affects people who put your domain in front of a GitHub file such as `app/[slug]/page.tsx` by hand. The link builder writes those characters as `%5B` and `%5D`, which work, and so does a browser with the service worker.

The server prints which site failed and why, never the link. If it meets a bug it stops, so run it under something that starts it again. The Compose file does.

## How fast it is

Measured on 25 December 2026 on a Ryzen 9 9950X3D that was also doing other work, with [bombardier](https://github.com/codesenberg/bombardier) on the same machine and 64 connections. Each number is the middle one of three runs.

| | |
| --- | --- |
| Clicks answered | 574,000 per second, 99% within 0.6 ms |
| Links shortened | 462,000 per second, 99% within 0.6 ms |
| Memory when idle | 10 MB |
| Memory after a million clicks | 18 MB |
| Memory after drawing three GitHub cards | 33 MB |
| The program | 3.8 MB, needs only the C library |

```sh
bombardier -c 64 -d 3s -H 'User-Agent: Mozilla/5.0' http://127.0.0.1:8080/x/jack/20
```

## Check a deployment

Set `base` to the address of your server or Worker.

```sh
base=http://127.0.0.1:8080
curl -fsS "$base/healthz"
curl -i "$base/x/20"
curl -fsS -A 'Discordbot/2.0' "$base/x/20"
curl -fsS -d 'https://youtu.be/jNQXAC9IVRw?si=discard&t=5' "$base/api/link"
```

Expect `ok`, an HTTP 307 redirect to X, HTML containing `discord:component-embed`, and your address followed by `/jNQXAC9IVRw?t=5`. If X withholds the post, the crawler also gets a redirect. On Cloudflare, `/healthz` checks only static file delivery.

## Test local changes

```sh
blood check && blood lint
blood test server
```
