# Deploying sharing.sh

The [Worker](../src/edge.rs) implements `Fetch` on `Sharing`. Its
`site` method selects the Rust build, browser link parser, public assets
and request limits. The [X preview code](../src/providers/x.rs) owns
the [FxTwitter settings](self-hosting.md#settings). `Sharing::default()`
leaves both off. [The sharing.sh stack](../spelter.rs) enables full previews.
The same types supply the native deployment settings and the values
decoded for each request.

[Spelter](https://github.com/OneNoted/spelter) discovers [spelter.rs](../spelter.rs).
That file selects the application, stack name, production domain and shared
state database. The deploy feature keeps the provider out of the Worker.
[wrangler.toml](../wrangler.toml) is for standalone Wrangler deployments.
Spelter reads its local and production settings from Rust.

The production stage, `prod`, owns two resources.

| Resource | What it manages |
| --- | --- |
| `Site` | The `sharing-is-caring` Worker, its modules, public assets, bindings and limits |
| `Apex` | The custom domain that points `sharing.sh` at the Worker |

Other stages have separate Worker names and no public domain. Deploying
one still creates a real Cloudflare resource. To host your own copy,
use [Wrangler](cloudflare.md) or the [standalone server](self-hosting.md).

## What happens on a push

The [Sharing workflow](../.github/workflows/deploy.yml) builds and tests
pull requests without production credentials. Pushes to `main` and manual
runs on `main` also deploy. A separate runner checks out a pinned version
of Spelter, downloads the release from the same run and checks the commit
is still current. Production deployments run one at a time.

The publisher checks the destination, file digests and binding names and
types embedded in the final Wasm. Its [Lean 4 policy](https://github.com/OneNoted/spelter/tree/master/crates/spelter-cloudflare/proof)
checks the public bindings, locked production plan and proposed upload. It can allow
one in-place Worker update with the domain unchanged. The proof covers
that decision. Review the application code and workflow independently.

The workflow compares both modules and all public assets with the live bytes.
Some regions receive a [Cloudflare Web Analytics](https://developers.cloudflare.com/web-analytics/get-started/)
beacon. The check allows that single insertion before `</body>` and
compares every original HTML byte. After deployment, a fresh runner tests
the public endpoints without production credentials.
A domain change, replacement or new resource binding requires a separate
reviewed deployment. When updating Spelter, pin the same commit in
[Cargo.toml](../Cargo.toml) and the workflow, then update the lockfile.

The GitHub `production` environment is limited to `main`. Its Cloudflare
token is scoped to the existing app Worker. A separate
[state Worker](https://github.com/OneNoted/spelter/tree/master/state-worker)
accepts a short-lived GitHub identity for this repository, workflow,
environment and stage. It holds the only D1 binding used by the deployment.
Serving a request to sharing.sh does not query deployment state.

## Inspect or build locally

Install the [Worker build tools](cloudflare.md#build-and-test). Run
`npm run dev` for the local site or `npm run test:dev` for a temporary
server and HTTP checks. Spelter generates a local Wrangler configuration
from the same site, without the production domain or D1 state. Edits to
Rust sources and `spelter.rs` rebuild the stack and Worker. A failed
build leaves the previous handler serving. Inspect the generated config
paths with `npm run dev -- --prepare`.

These commands also run without Cloudflare credentials. Use a new
directory for each release.

```sh
cargo install --locked --git https://github.com/OneNoted/spelter --rev a273684dc131383391d9193c8d3137ccad3c4d3e cargo-spelter
cargo spelter document --stage prod
cargo spelter build --stage prod --out target/release-site
node --test tests/worker.cjs
```

The same stack is also an ordinary Cargo binary. For example,
`cargo run --locked --features deploy --bin spelter -- document --stage prod`
prints the graph without installing the launcher. Local stacks and build
hooks run as your user. Review changes before executing them.

## Maintainer checks

Sign in with Wrangler or set `CLOUDFLARE_API_TOKEN` for direct access to
the Worker, zone and state database. The stack selects the account by
looking up the active zone for `sharing.sh`. Setting both
`CLOUDFLARE_ACCOUNT_ID` and `CLOUDFLARE_ZONE_ID` skips enumeration.

```sh
cargo spelter plan --stage prod
cargo spelter drift --stage prod --json
cargo spelter outputs --stage prod
python3 scripts/verify.py --previews
```

To run a public check from GitHub without deployment credentials, choose
**Run workflow** in Sharing and select **Check the live site without building
or deploying**. It checks the public endpoints and compares all committed
assets with the selected revision. A full deployment also verifies both
generated browser files and both Worker modules.

Expect `unchanged` for both resources after a matching deploy. The live
check tests health, redirects, URL shortening and errors. The optional
`--previews` requests check X, YouTube and GitHub metadata for Discord
and Slack, then fetch the PNGs for a repository and a line selection. Playback still
depends on the client and the original platform.

## Recovery

Revert a bad change on `main` to build and deploy the previous code.
For a transient failure, rerun the workflow on the current head. After a
hard interruption, confirm the prior runner has stopped, then follow
[Spelter’s lock recovery steps](https://github.com/OneNoted/spelter/tree/master/state-worker#failure-and-recovery).
Check drift and the plan before retrying.

For an intentional infrastructure change, coordinate with other maintainers
and pause automatic deploys. Back up the shared state to a private file
with `cargo spelter state export --stage prod`. Review the plan before
running `cargo spelter deploy --stage prod`. Check the account and state
if the plan proposes creating `Site` or replacing `Apex`. A new checkout
uses the shared D1 database. It needs no local state import.
