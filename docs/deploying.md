# Deploying sharing.sh

Push to `main`. The [Sharing workflow](../.github/workflows/deploy.yml) builds and tests the site and then runs [scripts/deploy.sh](../scripts/deploy.sh).

1. It uploads a new version of the Worker, which gets no visitors yet.
2. It [checks that version](../scripts/verify.py) on sharing.sh, by asking for it with a [header](https://developers.cloudflare.com/workers/versions-and-deployments/version-overrides/).
3. It sends all visitors to the new version and checks sharing.sh again.

If the first check fails, visitors never saw the release. If the second fails, the previous version comes back within a minute. Either way the run fails. [sharing.sh/version.txt](https://sharing.sh/version.txt) shows the commit that is live.

The check covers files, short links, redirects and previews for Discord and Slack. A preview that worked before the release has to work after it, so a source that is down does not stop a release. X posts are only checked after the switch, because their [Durable Object](https://developers.cloudflare.com/workers/versions-and-deployments/gradual-deployments/with-durable-objects/) belongs to the version with the visitors.

The build job has no credentials and also runs for pull requests from forks. Only the last step of the deploy job sees the Cloudflare token, which lives in the GitHub environment `production`. The token can edit this Worker and nothing else. The script never changes the domain, so to change `routes`, `workers_dev` or `preview_urls`, run `npm run deploy` by hand.

Re-running an old workflow run deploys that old commit. A cancelled run puts the previous version back too, but GitHub leaves it only ten seconds. Check the site by hand afterwards.

## Going back

Revert the change on `main`, or restore an earlier version right away. A restore brings back code, files, bindings and limits.

```sh
npx wrangler deployments list
npx wrangler rollback VERSION_ID
```

Cloudflare [refuses to go back](https://developers.cloudflare.com/workers/versions-and-deployments/rollbacks/#bindings) past a version that added, renamed or removed a Durable Object class. The script refuses to release such a change, because it cannot run beside the previous version. Release it by hand and alone, with code that does not use the class yet. Then release the code that does.

```sh
npm run build
npx wrangler versions upload
npx wrangler versions deploy VERSION_ID@100%
```

## Checking the live site

```sh
python3 scripts/verify.py
```

This requires every preview to work. `--working` only lists the ones that do.
