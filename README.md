# <img src="assets/icon.svg" width="42" alt=""> Sharing is Caring

**🩸 Written in [Blood](https://blood-lang.org/), from the server to the pictures in your chat.**

Paste a public post, paper, video, GitHub link or Hugging Face URL into [sharing.sh](https://sharing.sh/). Copy the short link into Discord, Slack or Telegram to preview it. Clicking it opens the original.

Use **Discord preview** to check the card before sending it. **Copy link** and **Share** prepare the preview in the background. Each action sends the clean public path to sharing.sh. Pasting alone keeps the URL in the browser on sharing.sh.

On phones with a share menu, choose **Share**. Install sharing.sh to receive links from other apps on devices that support web share targets.

For Chrome or Edge 116 and later, [download the extension](https://sharing.sh/right-click.zip), unzip it, open the browser’s Extensions page, enable Developer mode and choose **Load unpacked**. Select the extracted folder. Right-click a page or link and choose **Copy sharing.sh link**. The [extension](extension/) parses links locally and always uses sharing.sh.

The shortener runs in your browser. It strips tracking parameters like `si`, `s` and `igsh`. It keeps SoundCloud and YouTube timestamps, YouTube playlist positions, Reddit comment links, photo selections and GitHub line ranges.

| Paste | Copy |
| --- | --- |
| `https://youtu.be/jNQXAC9IVRw?si=abc&t=5s` | [sharing.sh/jNQXAC9IVRw?t=5](https://sharing.sh/jNQXAC9IVRw?t=5) |
| `https://x.com/jack/status/20?s=19` | [sharing.sh/x/jack/20](https://sharing.sh/x/jack/20) |
| `https://www.instagram.com/p/CmUv48DLvxd/?igsh=abc&img_index=2` | [sharing.sh/p/CmUv48DLvxd?i=2](https://sharing.sh/p/CmUv48DLvxd?i=2) |
| `https://www.tiktok.com/@scout2015/video/6718335390845095173?_r=1` | [sharing.sh/tt/scout2015/6718335390845095173](https://sharing.sh/tt/scout2015/6718335390845095173) |
| `https://bsky.app/profile/bsky.app/post/3n4dna47nzk2g` | [sharing.sh/b/bsky.app/3n4dna47nzk2g](https://sharing.sh/b/bsky.app/3n4dna47nzk2g) |
| `https://redd.it/173399` | [sharing.sh/rd/173399](https://sharing.sh/rd/173399) |
| `https://soundcloud.com/forss/flickermood` | [sharing.sh/sc/forss/flickermood](https://sharing.sh/sc/forss/flickermood) |
| `https://github.com/anomalyco/thorn/blob/dev/cli/ui.blood#L21-L23` | [sharing.sh/gh/anomalyco/thorn/b/dev/cli/ui.blood?L21-L23](https://sharing.sh/gh/anomalyco/thorn/b/dev/cli/ui.blood?L21-L23) |
| `https://huggingface.co/Qwen/Qwen4-35B-A3B` | [sharing.sh/hf/Qwen/Qwen4-35B-A3B](https://sharing.sh/hf/Qwen/Qwen4-35B-A3B) |
| `https://www.alphaxiv.org/abs/2601.22040` | [sharing.sh/alpha/2601.22040](https://sharing.sh/alpha/2601.22040) |

For [papers and archive items](assets/index.md#papers-and-archive-items), open **Discord preview** and choose **Full record** to read the full abstract or description and see all authors listed by the source. Use **Copy citation** for a plain-text reference. The card fits as much of the abstract as it can alongside publication details and links to the PDF, code or full text. When alphaXiv provides a video overview, Discord can play it inline.

Share public SoundCloud tracks and playlists only. For `on.soundcloud.com`, `vm.tiktok.com`, `vt.tiktok.com`, `tiktok.com/t/...` and Reddit `/r/.../s/...` app links, the server follows one redirect to find the original.

The [GitHub example](docs/previews.md#github) highlights three lines of code. Click the link to open the same selection on GitHub. Share a [repository](https://sharing.sh/gh/notes-supply/sharing-is-caring) for its own artwork and linked stats, a pull request for its status, or **Files changed** for a diff.

[Hugging Face previews](docs/previews.md#hugging-face) show model size, downloads and likes, with links to the files and discussion. You can also share datasets, Spaces and papers.

For an interactive app, share the [Claude Artifact or published ChatGPT Site](docs/previews.md#claude-and-chatgpt). A ChatGPT conversation link opens the chat and can show a generic preview.

Choose **Translate preview** to show the caption, excerpt or YouTube title in one or two languages. You can also add the language codes yourself. [sharing.sh/sv,es/x/jack/20](https://sharing.sh/sv,es/x/jack/20) shows Swedish and Spanish in chat and opens the original post on X. [How translation works](docs/previews.md#translations)

## Already pasted the link in chat?

Insert `sharing.sh/` after `https://`.

```text
https://x.com/jack/status/20?s=19
https://sharing.sh/x.com/jack/status/20?s=19
```

With this shortcut, `?s=19` is still visible in your message. The preview and redirect leave it out. Use the short link above to remove it before you send.

## In Discord

[Add the bot](https://sharing.sh/discord) to your account or your server.

- `/share` posts a short link with its preview, with a note above it if you like.
- `/short` gives you the short link without posting it.
- **Fix links** posts short versions of up to five links in someone’s message. Right-click the message, or hold it on a phone, and choose **Apps**.

`/share` and `/short` can translate the preview. The bot can’t read your chats. Discord sends it what you type into a command or the message you pick, along with details such as who asked and your language.

## How it works

Each link contains enough information to open the post without a database lookup. In `/x/jack/20`, keeping `jack` saves a redirect at X.

After you visit [sharing.sh](https://sharing.sh/), a supported browser can open even a brand-new share link without waiting for sharing.sh. [How redirects work and how to measure them](docs/redirects.md)

When a chat app asks for a preview, the server fetches the caption, media links and public counts. The original platform serves the media. [See how posts look in Slack and Discord](docs/previews.md#how-posts-fit-in-slack).

## Written in Blood

[Blood](https://github.com/anomalyco/blood) does the work everywhere:

- **On Cloudflare**, one WebAssembly module answers the requests for links, previews and pictures.
- **In your browser**, the same link parser makes the short links and opens them without waiting for the server.
- **In the chat**, the cards are drawn in Blood too, down to the letters and the PNG file.
- **On your own machine**, it all builds into one native program of 3.8 MB. It idles in 10 MB of memory and answers about 550,000 clicks per second on a [32-thread desktop](docs/self-hosting.md#how-fast-it-is).

JavaScript is left only where a browser or Cloudflare needs it: to react to clicks on the web page and in the extension, and to start the module and check Discord’s signature on Cloudflare.

Click **Written in Blood** at the bottom of [sharing.sh](https://sharing.sh/) to see it bleed, or paste `sharing.sh/blood` into a chat.

GitHub [does not know Blood yet](https://github.com/github-linguist/linguist/pull/8427), so its language bar for this repository leaves out most of the code. [Our own preview](https://sharing.sh/gh/notes-supply/sharing-is-caring) counts it, like it does for [every Blood project](docs/previews.md#github).

| Folder | Job |
| --- | --- |
| [links](links), [browser](browser) | Turn a URL into a short link and back. `browser` is the same parser for web pages |
| [content](content), [words](words) | What a preview consists of, and how text is cut, counted and escaped |
| [sharing](sharing) | Answer requests. One file or folder per site fetches its previews |
| [sharing/page](sharing/page), [cards](cards) | Write the page each chat app wants and draw the PNG cards |
| [worker](worker), [server](server) | The two hosts: Cloudflare and your own machine |
| [assets](assets), [extension](extension) | The link builder, its service worker and the right-click extension |
| [tests](tests), [scripts](scripts) | What every site answers and what each app should show, checks on the finished site, deploys and the sources of the pictures |

## API

```sh
curl https://sharing.sh/api/link -d 'https://youtu.be/jNQXAC9IVRw?si=abc&t=5s'
```

You get `https://sharing.sh/jNQXAC9IVRw?t=5` back. No key required. `/api/preview` returns the post behind a link as JSON: text, author, media and counts, and stars and languages for GitHub.

[Try it in your browser](https://sharing.sh/developers) · [Guide](https://sharing.sh/index.md) · [OpenAPI](https://sharing.sh/openapi.json)

Rust apps can parse links offline with [sharing-links](https://github.com/notes-supply/sharing-links).

## Run your own

Run `docker compose up --build`, then open `http://127.0.0.1:8080`.

[Host it yourself](docs/self-hosting.md), [put it on Cloudflare](docs/cloudflare.md), or read [how sharing.sh deploys](docs/deploying.md).

[MIT license](LICENSE)
