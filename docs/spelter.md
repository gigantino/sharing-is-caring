# How we deploy sharing.sh with Spelter

Spelter lets us describe Cloudflare resources in Rust. It compares that description with the current deployment and shows what would change before we publish.

We use it to manage two resources on the production stage, `prod`.

| Resource | What it manages |
| --- | --- |
| `Site` | The `sharing-is-caring` Worker, its JavaScript and WebAssembly modules, static assets and runtime settings |
| `Apex` | The custom domain that points `sharing.sh` at the Worker |

A code change usually updates only `Site`. Other stages get a separate Worker, such as `sharing-is-caring-check`, without a public domain. Deploying one still creates a real Cloudflare resource.

## Before you start

These commands require a separate, private Spelter checkout containing the deployment script (`scripts/sharing`) and Rust declaration (`examples/sharing/`). For your own domain, follow the [Wrangler guide](cloudflare.md) or [run the standalone server](self-hosting.md).

Run the commands below from the Spelter checkout. The script expects this repository at `../sharing-is-caring`. Set `SPELTER_SHARING_DIR` to its absolute path if you keep it elsewhere.

Install Python 3 and the [Worker build tools](cloudflare.md#build-and-test). For Cloudflare access, set `CLOUDFLARE_API_TOKEN` or sign in with Wrangler and put `wrangler` on your `PATH`. The script looks up the active `sharing.sh` zone unless you set both `CLOUDFLARE_ACCOUNT_ID` and `CLOUDFLARE_ZONE_ID`.

Use the existing production state. A fresh clone lacks the ownership records for the live Worker and domain. Keep the state private and out of Git.

## Build and review

```sh
scripts/sharing build
scripts/sharing plan --stage prod
```

The build copies the working files, including uncommitted changes, into `target/sharing-work`. It runs [build-worker.sh](../build-worker.sh) there and packages the modules, public assets and [wrangler.toml](../wrangler.toml) in `target/sharing`. Rebuild after editing the app. The plan reads the package.

For a code change, look for a new `bundle.digest` on `Site`. If the plan proposes creating the production Worker or replacing `Apex`, check the account, stage and state before proceeding.

## Deploy and verify

```sh
scripts/sharing deploy --stage prod
```

Spelter shows the plan again and asks for approval. Use Spelter for production so its state stays in sync with Cloudflare.

```sh
scripts/sharing verify --previews --modules
scripts/sharing drift --stage prod --json
```

- `verify` always checks production at `sharing.sh`. It compares the live assets with the package and checks shortening, redirects and error responses.
- `--previews` checks the X card and the YouTube player at 0:05. These requests check crawler metadata. Test playback in Discord itself.
- `--modules` downloads the deployed JavaScript and WebAssembly from Cloudflare and compares each file byte for byte with the package.
- `drift` compares Cloudflare with the recorded deployment. Expect `unchanged` for both `Site` and `Apex`.

## Retry or roll back

If a deployment stops midway, retry with the same package and stage. To roll back, set `SPELTER_SHARING_BUILD` to the absolute path of a saved package. Run the plan, deployment and verification commands again with that setting. Unset it before the next release.
