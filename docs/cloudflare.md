# Cloudflare Workers

This is how to run your own copy on Cloudflare. For sharing.sh itself, see [how it deploys](deploying.md).

## Build and test

You need [Blood](https://github.com/anomalyco/blood) in the version that the [workflow](../.github/workflows/deploy.yml) installs, Clang, LLD, Node.js 24, Python 3 and Chrome.

```sh
npm ci
npm run build
blood test
npm test
npm run dev
```

`blood test` checks the code in a few seconds. For every site it plays a [plain text file](../tests/sites) of made-up answers and what each app should then show, so a new case is a few lines of text. `npm test` runs the finished Worker and the web page in Chrome. `BUILD=/path/to/build npm test` tests another build. `npm run dev` starts it at [localhost:8787](http://127.0.0.1:8787). Cloudflare’s browsers and video tools are not available there, so X posts come from X's public pages and keep their posters.

## Deploy on your domain

1. Set the hostname in [wrangler.toml](../wrangler.toml). It must be in your Cloudflare zone. For Workers Free, remove `[limits]`.
2. Replace `sharing.sh` in the text files under [assets](../assets/) and in [scripts/site-images.sh](../scripts/site-images.sh). Run that script to redraw the icon and social card. It needs librsvg and Adwaita Sans.
3. Log in, check the account and deploy. Wrangler attaches the domain to your Worker and can change its DNS records.

```sh
npx wrangler login
npx wrangler whoami
npm run deploy
python3 scripts/verify.py --url https://share.example
```

The extension always uses sharing.sh.

### Discord bot

The Worker answers Discord’s commands at `/discord` and refuses requests that Discord did not sign. For a bot of your own:

1. Create an app in the [Discord Developer Portal](https://discord.com/developers/applications).
2. Put its public key in [wrangler.toml](../wrangler.toml), its ID in `INSTALL` in [discord.blood](../sharing/discord.blood) and your address in [discord.sh](../scripts/discord.sh). Deploy.
3. Connect the app and register the [commands](../scripts/discord.json) with its bot token. Repeat this only when the commands change.

```sh
DISCORD_TOKEN=... scripts/discord.sh
```

## What a request costs

- **Files and local redirects are free.** Cloudflare serves the [static files](https://developers.cloudflare.com/workers/static-assets/billing-and-limitations/), and the [service worker](redirects.md) answers clicks in the browser.
- **Everything else is one Worker request.** That covers other clicks, the API, crawlers and PNG cards. Previews and cards stay in the [cache](https://developers.cloudflare.com/workers/runtime-apis/cache/) of each Cloudflare location, usually for five minutes.
- **An X post starts a browser.** X gives posts to its own widget, so [Browser Run](https://developers.cloudflare.com/browser-run/) loads that widget once. A second engine helps when the first is slow, and X's public pages when both are. One [Durable Object](https://developers.cloudflare.com/durable-objects/) per post shares the answer between locations and deletes itself afterwards. Each engine may start ten times a minute per location.
- **GIFs and black video posters use the [media binding](https://developers.cloudflare.com/stream/transform-videos/bindings/).** It reads up to 16 MB of the video and returns one still or a sheet of frames, which Blood turns into a GIF. Both stay in the cache for a day. The binding is in beta and free for now.

One running copy of the Worker can wait for about 57 previews at the same time. Further chat apps get the original link without a preview until one is done, and clicks are never held back. The limit is `MOST_BUSY_BYTES` in [sandbox.js](../worker/sandbox.js), which keeps a copy within its 128 MB of memory.

Cloudflare sends requests from addresses that many Workers share. Some are worn out, so GitHub refuses them with status 429, now and then on every try from the same machine. The Worker asks once more through Cloudflare's [cache layer](https://developers.cloudflare.com/workers/runtime-apis/request/#the-cf-property-requestinitcfproperties), which leaves from another address, and stores nothing there.

[wrangler.toml](../wrangler.toml) limits the CPU time and the outgoing requests of each visit. Requests, CPU time and errors are under **Workers & Pages** in the **Metrics** tab. On Workers Paid, set a [spending alert](https://developers.cloudflare.com/billing/manage/spend-management/).
