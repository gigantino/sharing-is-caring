<img src="assets/icon.svg" width="100" alt="">

# Sharing is Caring

[Sharing is Caring](https://sharing.sh/) makes short links that show previews of public posts in Discord, Slack and Telegram. It supports X, Instagram, YouTube and Bluesky. Anyone who clicks a link goes to the original post.

Insert `sharing.sh/` after `https://` in a post URL. You can leave the rest of the URL alone.

```text
https://x.com/jack/status/20?s=19
https://sharing.sh/x.com/jack/status/20?s=19
```

For a shorter link, paste the URL into [sharing.sh](https://sharing.sh/) and choose **Copy link**. The example above becomes `https://sharing.sh/x/20`.

YouTube links keep their start time. For example, `https://www.youtube.com/watch?v=jNQXAC9IVRw&t=5s` becomes [sharing.sh/jNQXAC9IVRw?t=5](https://sharing.sh/jNQXAC9IVRw?t=5). Discord can play the video inline from 0:05.

## Supported links

| Source | API response path | What the preview shows |
| --- | --- | --- |
| X / Twitter | `/x/20` | Author, text, photos and direct video files |
| Instagram | `/p/CmUv48DLvxd` or `/r/Da0nIK8pENz` | Captions, photos, carousels and Reels |
| YouTube | `/jNQXAC9IVRw?t=5` | YouTube player for eligible videos, with the requested start time |
| Bluesky | `/b/bsky.app/3n4dna47nzk2g` | Author, text, photos and video posters |

The parser removes tracking parameters. It keeps YouTube timestamps and selected media. For example, `?img_index=2` becomes `?i=2` on Instagram. An X link to a specific video keeps the account name, as in `/x/elonmusk/1585341984679469056/v1`.

You can also replace the original hostname, paste a full URL after `https://sharing.sh/`, or use an existing FixupX, FixVX, FxTwitter, VxTwitter, ddInstagram, uuInstagram or FxBluesky URL. The service reads the original platform directly.

## Use the API

Send one public URL as plain text. You don't need an API key.

```sh
curl -fsS https://sharing.sh/link \
  -H 'Content-Type: text/plain' \
  --data-binary 'https://youtu.be/jNQXAC9IVRw?t=1m5s'
```

The response is `/jNQXAC9IVRw?t=65`. Prepend `https://sharing.sh` to get `https://sharing.sh/jNQXAC9IVRw?t=65`. The API checks the URL format without fetching the post. It returns HTTP 400 for an unsupported URL and HTTP 413 for a body larger than 4,096 bytes.

[Agent instructions](https://sharing.sh/llms.txt), [examples](assets/index.md) and the [OpenAPI description](https://sharing.sh/openapi.json) cover the same endpoint. Browsers with WebMCP can call `create_share_link` with a `url` field. The tool returns the full link without touching the clipboard.

## How previews work

The path contains the post ID. The server can reconstruct the destination without a database. Browsers get an HTTP 307 redirect. The server builds [Discord component embeds](https://docs.discord.com/developers/link-previews/component-embeds) for X, Instagram and Bluesky. Other chat apps can read [Open Graph tags](https://docs.discord.com/developers/link-previews/overview). Private, deleted or rate-limited posts can fall back to the original URL.

For YouTube, chat crawlers receive a preview with the official YouTube player URL, thumbnail and oEmbed discovery link. YouTube serves the video. Some videos restrict embedding, and some chat clients show only a thumbnail.

In a custom preview, the author links to the post. X and Bluesky previews also link to quoted posts when the source identifies them. Discord can play direct video files. Instagram sometimes supplies only a poster. The gallery includes alt text when the source provides it and space permits.

Discord allows [3,000 bytes for the whole card and up to ten gallery items](https://docs.discord.com/developers/link-previews/component-embeds). The preview uses the full caption when it fits. Longer posts keep the media and as many complete links as fit, with **Read full post** for the rest. Larger carousels link to the full gallery. To share a particular slide, use a link like `/p/CmUv48DLvxd?i=2`.

The Discord footer uses a small colour PNG for likes, replies or comments, reposts, quotes, bookmarks and views. Its alt text and the Open Graph description give the exact counts. A missing count stays hidden. Zero means the source reported zero.

The footer gets its own gallery below the post. When the post uses all ten media slots, or a full caption only fits with a smaller footer, the counts appear as text. YouTube keeps its native player.

- X syndication can supply an excerpt in place of a long post. For missing text or counts, the service checks the public post page on X for up to 1.5 seconds. Link cards can supply a preview image. The optional `FXTWITTER_COUNTS=true` setting sends the post ID to `api.fxtwitter.com` only if X still lacks repost, quote, bookmark or view counts. This extra lookup times out after two seconds.
- Instagram's public embed can include likes, comments and Reel views. The service also checks page metadata if the embed fails.
- For YouTube, the service requests the public watch page alongside oEmbed and waits up to 1.2 seconds for the description, likes and views. The player uses standard preview metadata and has no custom footer.
- Bluesky's public post API can include links, external card images, likes, replies, reposts, quotes and bookmarks.

The server caches metadata for five minutes and failed lookups for 15 seconds. Chat apps can keep their own copies longer. The server never signs in or stores the media. Instagram gallery links redirect to the platform's servers. Share only public URLs. Anyone with the link can identify the post, and the URL can appear in server logs.

## Run the standalone server

Use stable Rust with Cargo.

```sh
cargo run --release --locked
```

Or use Docker Compose.

```sh
docker compose up -d --build
```

Open [localhost:8080](http://127.0.0.1:8080). The binary includes the website. Its form sends the URL to the local `POST /link` endpoint. The in-memory cache holds up to 1,024 entries. Concurrent requests for the same post share a lookup. The standalone server allows up to 32 lookups at once.

### Put the server behind a reverse proxy

Point a domain at your server and enable HTTPS. With Caddy on the host, replace `share.example` with your domain in both places.

```caddyfile
share.example {
    reverse_proxy 127.0.0.1:8080
}
```

```sh
PUBLIC_ORIGIN=https://share.example docker compose up -d --build
```

| Variable | Default | Purpose |
| --- | --- | --- |
| `PUBLIC_ORIGIN` | unset | Set your public origin without a path. This updates site metadata and API examples and enables colour footers and short Instagram gallery URLs. Without it, the standalone server uses text for counts. |
| `FXTWITTER_COUNTS` | `false` | Request extra X counts from FxTwitter. |
| `PORT` | `8080` | Choose the local port that Compose publishes. |
| `BIND` | `127.0.0.1:8080` | Set the standalone listen address. The container listens on `0.0.0.0:8080` internally. |

Forward the original path, query and User-Agent. Disable shared HTML caching for share links so browsers and chat crawlers get the right response. Apply request limits at the proxy for a public installation.

## Run on Cloudflare Workers

The public site uses one Rust Worker on Cloudflare. Spelter manages the production deployment. You can deploy a separate instance with Wrangler.

Cloudflare hosts the site and the WebAssembly link parser as [static assets](https://developers.cloudflare.com/workers/static-assets/billing-and-limitations/). The form processes pasted links on the visitor's device. Each click, API call, preview request and Instagram gallery redirect uses one Worker request. Clicks and API calls skip provider lookups. A preview needs up to two upstream requests on a cache miss, or three with the optional FxTwitter fallback enabled.

Each footer image fetch adds one Worker request. Its URL encodes the public counts, so the Worker can draw the PNG without a provider request. The image is immutable and cacheable for a year. A new set of counts gets a new URL. The server never proxies video or photo bytes.

The [Cache API](https://developers.cloudflare.com/workers/runtime-apis/cache/) stores metadata at each Cloudflare location. Each request has a four-second lookup deadline and a 2 MiB limit per upstream response. The configuration limits CPU time to 20 milliseconds and subrequests to eight per invocation. Check the [plan limits](https://developers.cloudflare.com/workers/platform/limits/) and [pricing](https://developers.cloudflare.com/workers/platform/pricing/) for your account. Remove the `[limits]` block for Workers Free.

### Monitor costs

On Workers Paid, check requests and CPU time for this Worker under **Workers & Pages → Metrics**. Included usage is shared across the account. To get email when Workers usage exceeds a dollar threshold, use [Billing → Spend limits](https://developers.cloudflare.com/billing/manage/spend-management/) and leave **Block usage** off. These alerts cover Workers overages across the account and exclude the subscription fee.

### Build and test

Use stable Rust, Node.js 22.19 or newer, npm and a POSIX shell. Match the `wasm-bindgen-cli` version to the `wasm-bindgen` crate in `Cargo.lock`.

```sh
rustup target add wasm32-unknown-unknown
cargo install worker-build --version 0.9.0 --locked
cargo install wasm-bindgen-cli --version 0.2.130 --locked
npm ci
npm test
npm run check
npm run dev
```

`npm test` exercises the browser parser and compiled Worker with simulated upstream responses. `npm run check` builds the deployment bundle without publishing it. `npm run dev` starts the Worker on [port 8787](http://127.0.0.1:8787).

### Deploy your own instance

Change the route in [wrangler.toml](wrangler.toml) to a hostname in your Cloudflare zone. Replace `sharing.sh` in the text files under `assets/` and in [scripts/site-images.sh](scripts/site-images.sh). The Worker derives footer and Instagram gallery URLs from the request origin.

The repository includes the rendered artwork. To change it, run `sh scripts/site-images.sh` with librsvg, ImageMagick and Adwaita Sans installed. This rebuilds the social card, site icon and the mask for [the footer icons and digits](scripts/footer.svg). Bump the footer URL version when changing its appearance so clients fetch a fresh image.

Authenticate with the account that owns the zone. Deployment attaches the custom domain and can change its DNS.

```sh
npx wrangler login
npx wrangler whoami
CLOUDFLARE_ACCOUNT_ID="your-account-id" npm run deploy
```

## Check a deployment

```sh
base=http://127.0.0.1:8080
curl -fsS "$base/healthz"
curl -i "$base/x/20"
curl -fsS -A 'Discordbot/2.0' "$base/x/20"
curl -fsS --data-raw 'https://youtu.be/jNQXAC9IVRw?si=discard&t=5' "$base/link"
```

Expect `ok`, an HTTP 307 redirect to X, HTML with `discord:component-embed`, and the path `/jNQXAC9IVRw?t=5`. The health check only tests static asset delivery on Cloudflare. For public URLs, use the [Discord Embed Debugger](https://discord.com/developers/embeds) to inspect a preview.

Run the Rust tests and check both targets before publishing changes.

```sh
cargo test --locked
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo clippy --locked --lib --target wasm32-unknown-unknown -- -D warnings
```

## License

[MIT](LICENSE)
