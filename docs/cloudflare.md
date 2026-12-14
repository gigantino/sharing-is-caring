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

`npm test` runs the browser parser and the compiled Worker against simulated responses. `npm run check` builds the deployment bundle without publishing it. `npm run dev` starts the Worker at [localhost:8787](http://127.0.0.1:8787) using [Spelter’s Rust settings](spelter.md). Run `npm run test:dev` to check the local endpoints. Use `npx wrangler dev` to test your own changes to `wrangler.toml`.

## Deploy on your domain

1. Set the custom domain in [wrangler.toml](../wrangler.toml) to a hostname in your Cloudflare zone. For Workers Free, remove the `[limits]` block.
2. Replace `sharing.sh` in the text files under [assets](../assets/) and in [scripts/site-images.sh](../scripts/site-images.sh).
3. Install librsvg and Adwaita Sans. Run `sh scripts/site-images.sh` to rebuild the social card and site icon.

Log in and check the account before deploying. Wrangler attaches the domain to your Worker and can change its DNS records.

```sh
npx wrangler login
npx wrangler whoami
CLOUDFLARE_ACCOUNT_ID="your-account-id" npm run deploy
```

[Check the deployment](self-hosting.md#check-a-deployment) with your public URL. The Worker uses the request hostname for Instagram gallery links.

## Requests and costs

Cloudflare serves the site and WebAssembly parser as [static assets](https://developers.cloudflare.com/workers/static-assets/billing-and-limitations/). The browser shortens pasted URLs locally.

Each click that reaches the Worker, API call, preview request or Instagram gallery redirect uses one Worker request. [Local redirects](redirects.md) skip the Worker. Only previews and Instagram gallery redirects need post data. The [Cache API](https://developers.cloudflare.com/workers/runtime-apis/cache/) stores metadata at each Cloudflare location.

On a cache miss the Worker makes up to two requests to the original platform. The [optional FxTwitter lookup](self-hosting.md#settings) can add a third. The Worker allows four seconds per post lookup and two mebibytes per response.

[Translated previews](previews.md#translations) add one Google request per language on a translation cache miss. The two requests run in parallel with a 2.5 second timeout. The Worker caches the pair together, separately from the post.

The [Worker](../src/edge.rs) and [wrangler.toml](../wrangler.toml) limit each invocation to 20 milliseconds of CPU time and nine subrequests. The busiest case uses five external requests and two reads and two writes to the [Cache API](https://developers.cloudflare.com/workers/platform/limits/#cache-api-limits).

The original platform serves photos and videos. Counts are text in the preview and require no separate image request.

Check requests and CPU time under **Workers & Pages** in the **Metrics** tab. All Workers on the account share the [included usage](https://developers.cloudflare.com/workers/platform/pricing/). On Workers Paid, set [spending alerts](https://developers.cloudflare.com/billing/manage/spend-management/) with **Block usage** off for email only. These alerts cover account-wide Workers overages and exclude the subscription fee.
