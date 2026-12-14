# Cloudflare Workers

Use Wrangler to deploy your own copy on Cloudflare. For the production site at [sharing.sh](https://sharing.sh/), see [how we deploy with Spelter](spelter.md).

## Build and test

Install stable Rust, Node.js 22.19 or newer, npm and a POSIX shell. Run these commands in the repository root. The `wasm-bindgen-cli` version must match `wasm-bindgen` in [Cargo.lock](../Cargo.lock).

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

`npm test` runs the browser parser and the compiled Worker against simulated responses. `npm run check` builds the deployment bundle without publishing it. `npm run dev` starts the Worker at [localhost:8787](http://127.0.0.1:8787).

## Deploy on your domain

1. Set the custom domain in [wrangler.toml](../wrangler.toml) to a hostname in your Cloudflare zone. For Workers Free, remove the `[limits]` block.
2. Replace `sharing.sh` in the text files under [assets](../assets/) and in [scripts/site-images.sh](../scripts/site-images.sh).
3. Install librsvg, ImageMagick and Adwaita Sans. Run `sh scripts/site-images.sh` to rebuild the social card, site icon and footer artwork.

Log in and check the account before deploying. Wrangler attaches the domain to your Worker and can change its DNS records.

```sh
npx wrangler login
npx wrangler whoami
CLOUDFLARE_ACCOUNT_ID="your-account-id" npm run deploy
```

[Check the deployment](self-hosting.md#check-a-deployment) with your public URL. The Worker uses the request hostname for footer images and Instagram gallery links.

## Requests and costs

Cloudflare serves the site and WebAssembly parser as [static assets](https://developers.cloudflare.com/workers/static-assets/billing-and-limitations/). The browser shortens pasted URLs locally.

Each click, API call, preview request, Instagram gallery redirect or footer image fetch uses one Worker request. Only previews and Instagram gallery redirects need post data. The [Cache API](https://developers.cloudflare.com/workers/runtime-apis/cache/) stores metadata at each Cloudflare location.

On a cache miss the Worker makes up to two requests to the original platform. The [optional FxTwitter lookup](self-hosting.md#settings) can add a third. The Worker allows four seconds per lookup and two mebibytes per response. [wrangler.toml](../wrangler.toml) sets [limits](https://developers.cloudflare.com/workers/platform/limits/) of 20 milliseconds of CPU time and eight subrequests per invocation.

The original platform serves photos and videos. The Worker draws the footer using the counts in its URL. Clients can cache the image for a year. If you change the [footer artwork](../scripts/footer.svg), update the footer URL version.

Check requests and CPU time under **Workers & Pages** in the **Metrics** tab. All Workers on the account share the [included usage](https://developers.cloudflare.com/workers/platform/pricing/). On Workers Paid, set [spending alerts](https://developers.cloudflare.com/billing/manage/spend-management/) with **Block usage** off for email only. These alerts cover account-wide Workers overages and exclude the subscription fee.
