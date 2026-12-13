<img src="assets/icon.svg" width="100" alt="">

# Sharing is Caring

One self-hosted domain for sharing public posts in Discord, Slack, Telegram and other chats. The Rust server sends preview metadata to chat crawlers. People who click the link go straight to the original post.

**In chat, insert `share.example/` right after `https://`.** Use your server's hostname and leave the rest of the link alone, including any query string. The same edit works across all supported platforms.

```text
https://x.com/jack/status/20?s=19
https://share.example/x.com/jack/status/20?s=19
```

If you're starting with a URL on the clipboard, type `https://share.example/` and paste the full URL after it. You can save the prefix as a keyboard text replacement.

For the shortest version, paste the URL on the home page and choose **Copy link**. The example above becomes `https://share.example/x/20`. The path holds the post ID, so links keep working across restarts without a database.

## Supported links

| Source | Short path | Preview |
| --- | --- | --- |
| X / Twitter | `/x/20` | Author, text, photos and direct MP4s. A selected item keeps the handle, as in `/x/elonmusk/1585341984679469056/v1`. |
| Instagram | `/p/CmUv48DLvxd` or `/r/Da0nIK8pENz` | Captions, photos, carousels and Reels. Use `?i=2` to pick one item. |
| YouTube | `/jNQXAC9IVRw?t=5` | Thumbnail, title, channel and a watch button. Shorts, live and embed URLs become standard watch links. Start times are preserved in seconds. |
| Bluesky | `/b/bsky.app/3n4dna47nzk2g` | Author, text, photos and video posters. |

Replacing the original hostname also works. The paths `/jack/status/20`, `/x.com/jack/status/20` and `/https://x.com/jack/status/20` share a cache entry with `/x/20`. Posting any of those paths to `/link` returns the short path.

The service removes tracking parameters. It also accepts existing FixupX, FixVX, FxTwitter, VxTwitter, ddInstagram, uuInstagram and FxBluesky URLs and reads the original platform directly.

Discord gets a [component embed](https://docs.discord.com/developers/link-previews/component-embeds) alongside [Open Graph tags](https://docs.discord.com/developers/link-previews/overview). Inline playback requires an accessible video file. YouTube supplies a web player, so the button opens YouTube. When Instagram only exposes a poster, the preview uses that image. If a post is private, missing, rate-limited or unavailable, the crawler can fall back to the original URL.

## Engagement counts

Previews show the counts available at fetch time. A missing count is omitted, and an actual zero is shown. Counts are cached with the post for five minutes. Chat apps can keep their own copies longer.

- X normally includes likes and replies. Set `FXTWITTER_COUNTS=true` to also request reposts, quotes, bookmarks and views from FxTwitter. This sends the post ID to `api.fxtwitter.com` on a cache miss. The lookup runs alongside X with a two-second timeout. If it fails, the direct preview still works.
- Instagram can include likes, comments and Reel views.
- YouTube can include likes and views. A public watch page lookup runs alongside oEmbed with a 1.2-second timeout. The oEmbed card still works without counts.
- Bluesky can include likes, replies, reposts, quotes and bookmarks.

## Run locally

Use stable Rust with Cargo, or Docker Compose.

```sh
cargo run --release --locked
```

```sh
docker compose up -d --build
```

Open [localhost:8080](http://127.0.0.1:8080). The binary includes the page and icon. There is no database, Discord bot, API key or login to configure.

## Put it on your domain

Discord needs a publicly reachable URL. Point a domain at your server and put an HTTPS reverse proxy in front of the service. For example, with Caddy running on the host, replace `share.example` with your domain in both places.

```caddyfile
share.example {
    reverse_proxy 127.0.0.1:8080
}
```

```sh
PUBLIC_ORIGIN=https://share.example docker compose up -d --build
```

| Variable | Default | Use |
| --- | --- | --- |
| `PUBLIC_ORIGIN` | unset | Public scheme and hostname, with no path. Enables short Instagram gallery URLs so up to ten items fit within Discord's 3,000-byte limit. Without it, fewer items may fit. |
| `FXTWITTER_COUNTS` | `false` | Opt into extra X counts from FxTwitter. |
| `PORT` | `8080` | Local port published by Compose. |
| `BIND` | `127.0.0.1:8080` | Listen address for the standalone binary. The container listens on `0.0.0.0:8080` internally. |

Forward the original path, query and User-Agent. Leave shared HTML caching off at the proxy so browsers and preview crawlers get the right response. Apply request limits at the proxy for a public installation. Sharing a URL reveals it to the server operator and potentially to reverse proxy logs.

## Check a deployment

```sh
base=http://127.0.0.1:8080
curl -fsS "$base/healthz"
curl -i "$base/x/20"
curl -fsS -A 'Discordbot/2.0' "$base/x/20"
curl -fsS --data-raw 'https://youtu.be/jNQXAC9IVRw?si=discard&t=5' "$base/link"
```

Expect `ok`, a 307 redirect to X, HTML with `discord:component-embed`, and the normalized share path `/jNQXAC9IVRw?t=5`. For a public URL, check the result with the [Discord Embed Debugger](https://discord.com/developers/embeds).

## How it works

The server recognizes specific post formats and builds requests to fixed endpoints. X uses public tweet syndication data, Instagram uses the public captioned embed with a page metadata fallback, YouTube uses oEmbed, and Bluesky uses the public post thread API. These responses can change, especially on X and Instagram. The service never signs in or downloads the media itself. Short gallery URLs redirect to validated CDN URLs.

A bounded in-memory cache holds up to 1,024 entries for five minutes, or 15 seconds for failed lookups. Simultaneous requests for the same post share one lookup. Up to 32 lookups run at once, with a four-second total deadline and a 2 MiB response limit per request. Human clicks skip the lookup.

Run the offline checks with `cargo test --locked`, `cargo fmt --check` and `cargo clippy --locked --all-targets -- -D warnings`.
