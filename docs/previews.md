# Links and previews

The [link builder](https://sharing.sh/) gives you a complete URL. [`POST /link`](https://sharing.sh/index.md) returns just the path. Prefix it with `https://sharing.sh`.

| Source | Example path | What Discord shows |
| --- | --- | --- |
| X | `/x/20` | Post text, photos, videos and link cards |
| Instagram | `/p/CmUv48DLvxd?i=2` | The caption and the second slide of a carousel |
| Instagram Reels | `/r/Dg4LBFxBQFx` | A video if Instagram supplies one, otherwise a thumbnail |
| YouTube | `/jNQXAC9IVRw?t=65` | The YouTube player at 1:05 if the video allows embedding |
| Bluesky | `/b/bsky.app/3n4dna47nzk2g` | Post text, photos, link cards and video thumbnails |

Keep the query string when you paste a link. The shortener converts `t=1m5s` to `t=65` and `img_index=2` to `i=2`. An X link to a specific attachment keeps the account name, as in `/x/elonmusk/1585341984679469056/v1`.

You can also replace the hostname with `sharing.sh` or paste a full URL after `https://sharing.sh/`. The shortener accepts FixupX, FixVX, FxTwitter, VxTwitter, ddInstagram, uuInstagram and FxBluesky links.

In browsers with WebMCP, [`create_share_link`](https://sharing.sh/llms.txt) returns the full link without changing the clipboard.

## How posts fit in Discord

[Discord limits custom previews](https://docs.discord.com/developers/link-previews/component-embeds) to 3,000 bytes and ten gallery items. For longer posts, the server keeps the media and as many complete links as fit. **Read full post** opens the rest. X and Bluesky cards also link to quoted posts when available.

The colour footer abbreviates large counts. Its alt text gives exact numbers. The server omits missing counts and shows zero only when the source reports zero.

Counts appear as text if the gallery needs all ten slots or the caption needs the space. YouTube uses its own player without a footer.

## Where the data comes from

- **X** sometimes returns an excerpt. The server checks the public post page for missing text or counts and waits up to 1.5 seconds. [FxTwitter](self-hosting.md#settings) is optional and only supplies missing counts.
- **Instagram** supplies captions, media and counts through its public embed. If that fails, the server checks the post's Open Graph tags.
- **YouTube** supplies the title and thumbnail through oEmbed. The server also checks the watch page for a description, likes and views. It waits up to 1.2 seconds.
- **Bluesky** publishes posts, attachments and counts through its public API.

Browsers get an HTTP 307 redirect. Chat crawlers get HTML with Open Graph tags. The original platforms serve all photos and videos.

Share only public URLs. The path identifies the post and may appear in server logs.

## Missing or stale previews

The shortener checks the URL format without fetching the post. The server never signs in, so private posts have no preview. Deleted posts and rate limits can also prevent a preview.

The server caches metadata for five minutes and failed lookups for 15 seconds. Chat apps may keep previews longer. To see what the server returns, [request the link as a crawler](self-hosting.md#check-a-deployment) or use the [Discord Embed Debugger](https://discord.com/developers/embeds).
