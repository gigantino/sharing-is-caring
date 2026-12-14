# <img src="assets/icon.svg" width="42" alt=""> Sharing is Caring

Add `sharing.sh/` after `https://` to preview a public post in Discord, Slack or Telegram.

```text
https://x.com/jack/status/20?s=19
https://sharing.sh/x.com/jack/status/20?s=19
```

Paste the original URL into [sharing.sh](https://sharing.sh/) to get a shorter link like `https://sharing.sh/x/20`.

Both links open the original post on X. Instagram, YouTube and Bluesky work the same way. Short links drop tracking parameters but keep timestamps and selected photos or videos.

[Supported links and previews](docs/previews.md) · [API examples](https://sharing.sh/index.md) · [OpenAPI](https://sharing.sh/openapi.json)

## Run it locally

```sh
docker compose up --build
```

If you have Rust installed, run `cargo run --release --locked` instead.

Open [localhost:8080](http://127.0.0.1:8080). The server includes the website and needs no database or API keys.

[Self-hosting with Docker or Rust](docs/self-hosting.md) · [Cloudflare Workers](docs/cloudflare.md) · [MIT license](LICENSE)
