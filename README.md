# <img src="assets/icon.svg" width="42" alt=""> Sharing is Caring

[sharing.sh](https://sharing.sh/) turns public posts from X, Instagram, YouTube and Bluesky into short links with previews in Discord, Slack and Telegram.

Try pasting [sharing.sh/jNQXAC9IVRw?t=5](https://sharing.sh/jNQXAC9IVRw?t=5) into Discord. Hit play and *Me at the zoo* starts five seconds in. Click the link and YouTube opens at the same spot.

## Share a post

Insert `sharing.sh/` after `https://`. Leave the rest of the URL alone.

```text
https://x.com/jack/status/20?s=19
https://sharing.sh/x.com/jack/status/20?s=19
```

Paste the original into [sharing.sh](https://sharing.sh/) to get [sharing.sh/x/20](https://sharing.sh/x/20). Both versions give Discord the same preview. Here's a snapshot.

> [**jack**](https://x.com/jack/status/20) · X · 21 March 2006
>
> just setting up my twttr
>
> <img src="docs/images/x20-counts.png" width="288" alt="325,103 likes, 19,254 replies, 125,159 reposts, 8,114 quotes and 25,493 bookmarks">

Short links drop tracking parameters but keep timestamps and media selections. If you share the third photo in an Instagram carousel, Discord can show that photo. [See what each platform supports](docs/previews.md).

## How it works

The `20` in `/x/20` is the original post ID. The server uses it to rebuild the URL without a database.

When Discord requests the link, the server fetches the post and builds a preview with the text, media links and public counts. When you click, the server redirects you to the original post. Photos and videos load directly from the source.

## Shorten a link from a script

```sh
curl -fsS https://sharing.sh/link \
  -H 'Content-Type: text/plain' \
  --data-binary 'https://youtu.be/jNQXAC9IVRw?t=5s'
```

The [API](https://sharing.sh/index.md) needs no key. It returns just the path, `/jNQXAC9IVRw?t=5`. Add `https://sharing.sh` in front to get the full link. The [OpenAPI spec](https://sharing.sh/openapi.json) lists the error responses.

## Run it yourself

Run `docker compose up --build` or `cargo run --release --locked` in the repository root. Open [localhost:8080](http://127.0.0.1:8080).

You can [host the Rust server](docs/self-hosting.md) or [deploy your own Cloudflare Worker](docs/cloudflare.md). We use [Spelter](docs/spelter.md) to define the Worker and the `sharing.sh` domain in Rust and deploy them together.

[MIT license](LICENSE)
