# Discord bot

Slash commands for [sharing.sh](https://sharing.sh), in every server and DM. [Add it to your account](https://discord.com/oauth2/authorize?client_id=1586103482342183038&integration_type=1&scope=applications.commands).

- `/share` posts a short link with its preview, plus an optional note and translation.
- `/short` gives you the short link without posting it.
- **Fix links**, under **Apps** when you right-click a message, posts short versions of its links.

The bot is written in Blood and shortens links with the [parser](../links) of sharing.sh. It only asks sharing.sh about links that need a lookup, such as `vm.tiktok.com`. [worker.js](worker.js) checks Discord's signature and starts the module on Cloudflare.

To run your own, create a Discord app, turn on **Public Bot** if others may add it, and install [Blood](https://github.com/anomalyco/blood) and LLD. This deploys it to Cloudflare or updates it:

```sh
npm ci
DISCORD_TOKEN=... node discord/setup.mjs
```
