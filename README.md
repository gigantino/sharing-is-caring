# <img src="assets/icon.svg" width="42" alt=""> Sharing is Caring

Paste a public link from X, Instagram, YouTube, Bluesky, Claude or ChatGPT into [sharing.sh](https://sharing.sh/). Copy the short link into Discord, Slack or Telegram to preview the post. Clicking it opens the original.

The shortener runs in your browser. It strips tracking parameters like `si`, `s` and `igsh` and keeps video timestamps and photo selections.

| Paste | Copy |
| --- | --- |
| `https://youtu.be/jNQXAC9IVRw?si=abc&t=5s` | [sharing.sh/jNQXAC9IVRw?t=5](https://sharing.sh/jNQXAC9IVRw?t=5) |
| `https://x.com/jack/status/20?s=19` | [sharing.sh/x/jack/20](https://sharing.sh/x/jack/20) |
| `https://www.instagram.com/p/CmUv48DLvxd/?igsh=abc&img_index=2` | [sharing.sh/p/CmUv48DLvxd?i=2](https://sharing.sh/p/CmUv48DLvxd?i=2) |
| `https://bsky.app/profile/bsky.app/post/3n4dna47nzk2g` | [sharing.sh/b/bsky.app/3n4dna47nzk2g](https://sharing.sh/b/bsky.app/3n4dna47nzk2g) |

The YouTube link plays *Me at the zoo* from 0:05 in Discord. The Instagram link picks the second photo in the carousel.

[Claude Artifacts and ChatGPT shares](docs/previews.md#claude-and-chatgpt) work too. A new ChatGPT share shows the chat title and a short excerpt from the first answer. A published Site can show its cover image.

Choose **Translate preview** to show the caption, excerpt or YouTube title in one or two languages. You can also add the language codes yourself. [sharing.sh/sv,es/x/jack/20](https://sharing.sh/sv,es/x/jack/20) shows Swedish and Spanish in chat and opens the original post on X. [How translation works](docs/previews.md#translations)

## Already pasted the link in chat?

Insert `sharing.sh/` after `https://`.

```text
https://x.com/jack/status/20?s=19
https://sharing.sh/x.com/jack/status/20?s=19
```

With this shortcut, `?s=19` is still visible in your message. The preview and redirect leave it out. Use the short link above to remove it before you send.

## How it works

Each link contains enough information to open the post without a database lookup. In `/x/jack/20`, keeping `jack` saves a redirect at X.

After you visit [sharing.sh](https://sharing.sh/), a supported browser can open even a brand-new share link without waiting for sharing.sh. [How redirects work and how to measure them](docs/redirects.md)

When a chat app asks for a preview, the server fetches the caption, media links and public counts. The original platform serves the photos and videos. [See what Discord shows for each platform](docs/previews.md).

## API

```sh
curl -fsS https://sharing.sh/link \
  -H 'Content-Type: text/plain' \
  --data-binary 'https://youtu.be/jNQXAC9IVRw?si=abc&t=5s'
```

The response is `/jNQXAC9IVRw?t=5`. Prepend `https://sharing.sh` to get the full URL. No API key required.

[More examples](https://sharing.sh/index.md) · [OpenAPI](https://sharing.sh/openapi.json)

## Self-hosting

Run `docker compose up --build` or `cargo run --release --locked`, then open `http://127.0.0.1:8080`.

You can [run the Rust server behind a reverse proxy](docs/self-hosting.md) or [deploy a Cloudflare Worker](docs/cloudflare.md). Pushes to `main` deploy sharing.sh with [Spelter](docs/spelter.md).

[MIT license](LICENSE)
