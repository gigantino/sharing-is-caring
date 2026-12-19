# Deploying sharing.sh

The [Worker](../src/edge.rs) implements `Fetch` on `Sharing`. Its
`site` method selects the Rust build, browser link parser, public assets
and request limits. The [X preview code](../src/providers/x.rs) declares
the `X_WIDGET` service binding. It points to the private
[`sharing-is-caring-x` Worker](../widget/index.js) in the same account.

[Spelter](https://github.com/OneNoted/spelter) discovers [spelter.rs](../spelter.rs).
That file selects the application, stack name, production domain and shared
state database. The deploy feature keeps the provider out of the Worker.
[wrangler.toml](../wrangler.toml) is for standalone Wrangler deployments.
Spelter reads its production settings from Rust.

The production stage, `prod`, owns two resources.

| Resource | What it manages |
| --- | --- |
| `Site` | The `sharing-is-caring` Worker, its modules, public assets, bindings and limits |
| `Apex` | The custom domain that points `sharing.sh` at the Worker |

Other stages have separate Worker names and no public domain. Deploying
one still creates a real Cloudflare resource. To host your own copy,
use [Wrangler](cloudflare.md) or the [standalone server](self-hosting.md).

## Deploy the two Workers

The [Sharing workflow](../.github/workflows/deploy.yml) builds and tests
pull requests without production credentials. Its pinned publisher only
accepts plain text bindings. It rejects a release containing `X_WIDGET`,
so publishing this stack requires a separate reviewed deployment.
Use the [maintainer checks](#maintainer-checks) to confirm the account
and plan before deploying.

Deploy the private Worker with Wrangler before the first site deployment
and whenever its code or configuration changes. It has no public route. Wrangler also manages its per-post Durable Object namespace and migrations.
Spelter manages the site and domain.

```sh
npm run deploy:widget
cargo spelter plan --stage prod
cargo spelter deploy --stage prod
python3 scripts/verify.py --previews
```

The GitHub `production` environment is limited to `main`. Its Cloudflare
token is scoped to the existing app Worker. A separate
[state Worker](https://github.com/OneNoted/spelter/tree/master/state-worker)
accepts a short-lived GitHub identity for this repository, workflow,
environment and stage. It holds the only D1 binding used by the deployment.
Serving a request to sharing.sh does not query deployment state.

## Inspect or build locally

Install the [Worker build tools](cloudflare.md#build-and-test). Run
`npm run dev` for the local site or `npm run test:dev` for a temporary
server and HTTP checks. Wrangler runs the local Workers together because
Spelter’s local site command accepts only plain text bindings.

These commands also run without Cloudflare credentials. Use a new
directory for each release.

```sh
cargo install --locked --git https://github.com/OneNoted/spelter --rev a273684dc131383391d9193c8d3137ccad3c4d3e cargo-spelter
cargo spelter document --stage prod
cargo spelter build --stage prod --out target/release-site
node --test tests/*.cjs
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

Revert a bad change on `main` and deploy the previous code as above.
For a transient failure, check the plan before retrying. After a
hard interruption, confirm the prior runner has stopped, then follow
[Spelter’s lock recovery steps](https://github.com/OneNoted/spelter/tree/master/state-worker#failure-and-recovery).
Check drift and the plan before retrying.

For an intentional infrastructure change, coordinate with other maintainers
and pause automatic deploys. Back up the shared state to a private file
with `cargo spelter state export --stage prod`. Review the plan before
running `cargo spelter deploy --stage prod`. Check the account and state
if the plan proposes creating `Site` or replacing `Apex`. A new checkout
uses the shared D1 database. It needs no local state import.
