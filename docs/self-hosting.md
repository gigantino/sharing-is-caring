# Self-hosting with Docker or Rust

The standalone server includes the website. The form sends pasted links to your own `POST /link` endpoint. For Cloudflare, see the [Workers guide](cloudflare.md).

## Start the server

Run one of these commands in the repository root.

| Runtime | Command |
| --- | --- |
| Docker Compose | `docker compose up -d --build` |
| Stable Rust | `cargo run --release --locked` |

Open [localhost:8080](http://127.0.0.1:8080). The server keeps up to 1,024 posts in memory and runs up to 32 lookups at once. Concurrent requests for the same post share a lookup.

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
| `PUBLIC_ORIGIN` | Unset | The server uses your public URL for metadata, API examples, colour footers and short Instagram gallery links. Omit the path. Without this setting, counts appear as text. |
| `PORT` | `8080` | Docker Compose publishes this port on the host's loopback interface. |
| `BIND` | `127.0.0.1:8080` | The Rust binary listens here. The container uses `0.0.0.0:8080` internally. |
| `FXTWITTER_COUNTS` | `false` | Set this to `true` to request missing X counts from FxTwitter. |

With `FXTWITTER_COUNTS=true`, the server sends the post ID to `api.fxtwitter.com` only if X omits repost, quote, bookmark or view counts. The request times out after two seconds.

## Check a deployment

Set `base` to the address of your server or Worker.

```sh
base=http://127.0.0.1:8080
curl -fsS "$base/healthz"
curl -i "$base/x/20"
curl -fsS -A 'Discordbot/2.0' "$base/x/20"
curl -fsS --data-raw 'https://youtu.be/jNQXAC9IVRw?si=discard&t=5' "$base/link"
```

Expect `ok`, an HTTP 307 redirect to X, HTML containing `discord:component-embed`, and the path `/jNQXAC9IVRw?t=5`. On Cloudflare, `/healthz` checks only static file delivery.

## Test local changes

```sh
cargo test --locked
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
```
