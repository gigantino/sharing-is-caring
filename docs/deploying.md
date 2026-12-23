# Deploying sharing.sh

Push to `main`. The [Sharing workflow](../.github/workflows/deploy.yml) builds and tests the site, deploys it with Wrangler and checks sharing.sh. If the check fails, it puts the previous version back and the run fails. [sharing.sh/version.txt](https://sharing.sh/version.txt) shows the commit that is live.

To host your own copy, use [Wrangler](cloudflare.md) or the [standalone server](self-hosting.md).

## How a deploy works

The build job runs without credentials, also for pull requests from forks. The deploy job takes the finished files and runs [scripts/deploy.sh](../scripts/deploy.sh). Only that step sees the Cloudflare token, which lives in the GitHub environment `production` and is limited to `main`.

The check covers redirects, previews and the private X Worker. One preview site being down does not undo a release. An undo restores code, public files, bindings and limits. It leaves the domain and log settings alone.

Re-running an old workflow run deploys that old commit. If a run is cancelled during a deploy, check the site by hand.

## The private X Worker

`sharing-is-caring-x` is deployed by hand whenever [widget](../widget/) changes, before the site.

```sh
npm run deploy:widget
```

## Going back

Revert the change on `main`, or restore an earlier version right away.

```sh
npx wrangler deployments list
npx wrangler rollback VERSION_ID
```

## Checking the live site

```sh
python3 scripts/verify.py --previews
```

This also fetches preview cards for X, GitHub, Hugging Face and YouTube as Discord and Slack. Whether a video plays still depends on the chat app and the original site.
