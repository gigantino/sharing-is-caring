# Cloudflare Workers

Use Wrangler to deploy your own copy on Cloudflare. For the production site at [sharing.sh](https://sharing.sh/), see [how we deploy with Spelter](spelter.md).

## Build and test

Install stable Rust, Node.js 22.19 or newer and npm. Run these commands in the repository root. The `wasm-bindgen-cli` version must match `wasm-bindgen` in [Cargo.lock](../Cargo.lock).

```sh
rustup target add wasm32-unknown-unknown
cargo install worker-build --version 0.9.0 --locked
cargo install wasm-bindgen-cli --version 0.2.130 --locked
npm ci
cargo clippy --locked --lib --target wasm32-unknown-unknown -- -D warnings
npm test
npm run check
npm run dev
```

`npm test` runs the browser parser and the compiled Worker against simulated responses. `npm run check` builds both Workers without publishing them. `npm run dev` starts the site and private X widget Worker locally at [localhost:8787](http://127.0.0.1:8787). Wrangler may download a browser on the first X lookup. Run `npm run test:dev` to check the local site and redirects without loading posts.

## Deploy on your domain

1. Set the custom domain in [wrangler.toml](../wrangler.toml) to a hostname in your Cloudflare zone. For Workers Free, remove the `[limits]` block.
2. Replace `sharing.sh` in the text files under [assets](../assets/) and in [scripts/site-images.sh](../scripts/site-images.sh).
3. Install librsvg and Adwaita Sans. Run `sh scripts/site-images.sh` to rebuild the social card and site icon.

Log in and check the account before deploying. Deploy the private [widget Worker](../widget/wrangler.toml) first. If you rename it, change the `X_WIDGET` service target in [wrangler.toml](../wrangler.toml) too. Wrangler attaches the domain to your Worker and can change its DNS records.

```sh
npx wrangler login
npx wrangler whoami
export CLOUDFLARE_ACCOUNT_ID="your-account-id"
npm run deploy:widget
npm run deploy
```

[Check the deployment](self-hosting.md#check-a-deployment) with your public URL. The Worker uses the request hostname for Instagram gallery links.

## Video thumbnails

Slack previews replace an almost black X poster with a later frame from [Media Transformations](https://developers.cloudflare.com/stream/transform-videos/). In the Cloudflare dashboard, open **Transformations**, enable your zone and allow `video.twimg.com` as a source. Until then those previews have no thumbnail. Each frame counts as one transformation per month.

## Requests and costs

Cloudflare serves the site and WebAssembly parser as [static assets](https://developers.cloudflare.com/workers/static-assets/billing-and-limitations/). The browser shortens pasted URLs locally. Copy, Share and Discord preview submit the clean path to `POST /preview`, which uses the crawler cache. Preview preparation runs independently of the clipboard. The packaged browser extension targets sharing.sh. After changing the parser, run `npm run build` and `python3 scripts/extension.py` to refresh its bundled copy.

Each click that reaches the Worker, API call, preview request, GitHub card image or Instagram gallery redirect uses one Worker request. [Local redirects](redirects.md) skip the Worker. The [Cache API](https://developers.cloudflare.com/workers/runtime-apis/cache/) stores metadata and rendered PNGs at each Cloudflare location.

Most previews need one or two requests on a cache miss. The HTTP client usually allows four seconds per lookup and up to two mebibytes per response. Internet Archive metadata can take up to six seconds within a 6.5-second lookup budget.

On an X preview cache miss, a private [service binding](https://developers.cloudflare.com/workers/runtime-apis/bindings/service-bindings/) runs a [script](https://developers.cloudflare.com/browser-run/script/) alongside Chromium to load X’s own widget. One [Durable Object](https://developers.cloudflare.com/durable-objects/) per public X post shares in-flight requests and successful widget data across locations. Deploying the private Worker creates its SQLite namespace. Each object schedules deletion after five minutes. A request after three minutes can refresh the data in the background. There is no periodic polling. The site keeps a local copy for up to one minute within that window. Object requests, storage, alarms and browser sessions count toward Cloudflare usage. After 400 milliseconds the Worker can start checking [X’s oEmbed response](https://docs.x.com/x-for-websites/oembed-api) for public text, a quoted post or an attachment. If Chromium fails or takes over 1.3 seconds, [Kitesurf](https://developers.cloudflare.com/browser-run/kitesurf/) can load the widget too, and the video player can start if needed. The full widget result takes priority until the 4.65-second deadline. An explicit denial or rate limit from X does not start a retry. Wrangler uses Puppeteer during local development.

Each widget engine allows ten starts per minute per Cloudflare location. The public X video player has a separate limit of ten starts per minute per location. [Browser Run usage](https://developers.cloudflare.com/browser-run/pricing/) counts toward the account’s limits. The site allows five seconds for the widget and another 1.5 seconds for the public X page if the widget times out or recovery returns only part of the post. Browsers visiting a shared link skip the widget.

GitHub repository previews fetch a page prefix and two small sidebar responses in parallel. Large READMEs can push the About section beyond the first 240 KiB, requiring a fourth fetch. If GitHub omits an expected section, the Worker can fill gaps from the public REST API. When both the page and API are busy, a matching public About panel can still supply the description and counts. A click on a GitHub link skips all of this.

[Translated previews](previews.md#translations) add one Google request per language on a translation cache miss. The two requests run in parallel with a 2.5 second timeout. The Worker caches the pair together, separately from the post.

The [Worker](../src/edge.rs) and [wrangler.toml](../wrangler.toml) limit each invocation to 20 milliseconds of CPU time and eleven subrequests. Two slots cover cached short-link resolution. A GitHub preview reserves two [cache operations](https://developers.cloudflare.com/workers/platform/limits/#cache-api-limits) for metadata, leaving up to seven upstream requests including redirects. A PNG request reserves two more for the image, leaving five for metadata. Image requests skip short-link resolution, so those two slots become available for portraits after the metadata lookup.

On a repository image cache miss, the Worker fetches the owner’s logo and up to three contributor photos in parallel at 84 pixels. The logo takes priority. If the owner also contributed, both placements use the same download. When only an author count is available, it can spend one of those requests on the public contributor list. Each photo has a 32 KiB limit and a 750 ms timeout. If both caches are cold, the Worker can skip writing the metadata to fit one more photo. It still caches the finished PNG.

When the widget fails, the private Worker can reuse attachment links for 30 minutes if X still confirms the post ID, author and attachment link. Otherwise it can load X’s public video player. For short clips it checks for unencrypted H.264 video and optional AAC audio on `video.twimg.com`. It can show a still image when playback is unavailable.

A request for `/media/x/…mp4` goes to the private Worker. On a cache miss, [Mediabunny](https://github.com/Vanilagy/mediabunny) combines the tracks without re-encoding. The Worker accepts at most 32 segments per track and 10 MiB of input per video, with five parallel downloads. It allows ten new assemblies per minute per location and caches complete files for five minutes. These requests can exceed the [Workers Free subrequest limit](https://developers.cloudflare.com/workers/platform/limits/). The site Worker’s eleven-request limit is separate.

The original platform serves other photos and videos. Social post counts are text in the preview. GitHub cards use a separate PNG request when the chat app loads the image.

Check requests and CPU time under **Workers & Pages** in the **Metrics** tab. All Workers on the account share the [included usage](https://developers.cloudflare.com/workers/platform/pricing/). On Workers Paid, set [spending alerts](https://developers.cloudflare.com/billing/manage/spend-management/) with **Block usage** off for email only. These alerts cover account-wide Workers overages and exclude the subscription fee.
