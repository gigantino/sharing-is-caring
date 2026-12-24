# Links and previews

The [link builder](https://sharing.sh/) gives you a complete URL. [`POST /link`](https://sharing.sh/index.md) returns just the path. Prefix it with `https://sharing.sh`.

| Source | Example path | What Discord shows |
| --- | --- | --- |
| X | `/x/jack/20` | Post text, quotes, photos, videos and link cards |
| Instagram | `/p/CmUv48DLvxd?i=2` | The caption and the second slide of a carousel |
| Instagram Reels | `/r/Dg4LBFxBQFx` | A video if Instagram supplies one, otherwise a thumbnail |
| TikTok | `/tt/scout2015/6718335390845095173` | The caption, public counts and a still from the video, or the photos in a photo post |
| YouTube | `/jNQXAC9IVRw?t=65` | The YouTube player at 1:05 if the video allows embedding |
| SoundCloud | `/sc/excision/robokitty?t=83` | Artwork, artist, duration, credits and public counts. The link opens at 1:23. |
| Reddit | `/rd/1b82ahh/comment/ktqi0g4` | Discussion title, subreddit and comment author when available. Open the link to read the comment. |
| Bluesky | `/b/bsky.app/3n4dna47nzk2g` | Post text, photos, link cards and video thumbnails |

When X includes a quoted post or repost, Discord shows its author, text and media below the post you shared. Each author links to their own post. Counts belong to the post you shared. A second nested quote or an unavailable post stays a link when X supplies its ID.

## What survives shortening

The browser form and API rebuild the link from the post ID, any required account name and the options below. This drops tracking parameters such as `si`, `s`, `igsh`, `cnvx` and `utm_source`. YouTube links keep the playlist, index and highlighted comment. A SoundCloud timestamp such as `#t=1:23` becomes `?t=83` for chat and returns to a timestamp when opened. Opening a link still takes you to the original platform, where its usual cookies and analytics apply.

Keep the query string when you paste a link. The shortener converts `t=1m5s` to `t=65` and `img_index=2` to `i=2`. An X link to a specific attachment ends with a selector, as in `/x/elonmusk/1585341984679469056/v1`.

You can also replace the hostname with `sharing.sh` or paste a full URL after `https://sharing.sh/`. The shortener accepts FixupX, FixVX, FxTwitter, VxTwitter, ddInstagram, uuInstagram and FxBluesky links.

In browsers with WebMCP, [`create_share_link`](https://sharing.sh/llms.txt) returns the full link without changing the clipboard.

## GitHub

Paste a public file URL into the builder. **Choose lines** lets you select a range without visiting GitHub again. If you already highlighted lines on GitHub, paste the URL as it is.

| GitHub link | Preview |
| --- | --- |
| [Repository](https://sharing.sh/gh/notes-supply/sharing-is-caring) | Description, stars, forks, contributors, commits, open issues and pull requests, plus GitHub’s language breakdown |
| [File](https://github.com/anomalyco/thorn/blob/dev/cli/ui.blood#L21-L23) or public Gist | Code with line numbers, syntax colors and the selected range highlighted. Image files show the original image. |
| [Pull request](https://github.com/react/react/pull/13502) | Status, author, summary, lines added and removed, files changed and comments |
| [Files changed](https://github.com/react/react/pull/13502/files), commit or comparison | A short diff from the first changed text file or the change you linked to |
| Issue, discussion or release | The title and opening text |
| Issue comment or pull request review | The comment and, for inline reviews, the surrounding change |
| Folder or profile | A directory listing or the public bio |

When editing a file link in chat, insert `sharing.sh/` after `https://` and change `#L21-L23` to `?L21-L23`. Chat apps omit fragments when fetching previews. The builder makes this change for you and the redirect puts the highlight back. Use a commit permalink to keep the selection stable as the branch changes.

In Discord, click a count below the image to see releases, commits, open issues or pull requests. The README link jumps to the project’s introduction. When GitHub supplies a table of contents, the preview can link directly to sections such as installation and examples.

Repositories with a custom social preview on GitHub keep that image. Discord shows the primary language, license and available counts below the artwork. For example, [frame-rust](https://sharing.sh/gh/aliumutidiz/frame-rust) shows the project’s own screenshot.

The accent follows GitHub’s color for the most-used language. If GitHub reports no language, the accent stays mint. The language bar shows the proportions and labels as many languages as fit.

Generated covers show the owner’s avatar, default branch and license when available. They include stars, forks and contributors, with up to three contributor photos. The image description lists the languages and counts. GitHub caps large issue and pull request counts at **5K+**.

Long descriptions, links and text the image fonts can’t draw stay in the Discord message above the stats.

If GitHub’s sidebar is unavailable, the card can use [language byte counts](https://docs.github.com/en/rest/repos/repos#list-repository-languages) and [author records](https://docs.github.com/en/rest/repos/repos#list-repository-contributors). **Authors** includes anonymous records and can differ from **Contributors**. Incomplete repository previews expire after a minute on the server. Chat apps can keep their own copies longer.

Discord and Slack can display a PNG drawn from the public content. Short selections include a few surrounding lines in gray. In Discord, **Raw** opens the file for copying, **Blame** shows who changed the selected lines, and **History** opens the file’s commits. If a snippet contains characters the bundled fonts can't draw, the preview keeps it as text.

File and pull request diff previews read up to 128 KiB from GitHub. File previews start with up to 12 lines, or 18 selected lines when they fit. A click always opens the full selection. GitHub previews never go to the translation service.

The server caches the source across line selections for five minutes, or an hour for files pinned to a full commit hash. It renders and caches each PNG only when a client asks for it. Opening a share link skips both the GitHub request and the renderer. [GitHub API limits](https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api) can leave a simpler preview or just the link.

## Hugging Face

Paste a public `huggingface.co` or `hf.co` link into the builder. You can also replace `huggingface.co/` with `sharing.sh/hf/`.

| Link | Preview |
| --- | --- |
| [Model](https://sharing.sh/hf/Qwen/Qwen4-35B-A3B) | Task, format, license, parameters, downloads and likes. A base model link appears when available. |
| [Dataset](https://sharing.sh/hf/datasets/rajpurkar/squad) | Task, format, row range, downloads and a short description. **Viewer** opens the data. |
| [Space](https://sharing.sh/hf/spaces/gradio/hello_world) | App framework, last reported status, hardware and likes. The preview leaves sleeping Spaces asleep. |
| [Paper](https://sharing.sh/hf/papers/1706.03762) | Authors, abstract excerpt, linked projects and shortcuts to arXiv and the PDF. |

Other supported links include profiles, organizations, collections, discussions, blog articles and Hub posts. A file or dataset row opens at the selection you shared. Its preview shows the repository. The builder keeps line anchors, viewer rows and explicit `?download=true` on file downloads.

For repositories, the server reads public fields from the [Hub API](https://huggingface.co/docs/hub/api). [Download counts](https://huggingface.co/docs/huggingface_hub/en/package_reference/hf_api) cover the past 30 days. The renderer never downloads model weights or dataset rows. Gated models can show public details. Private or unavailable pages send readers straight to Hugging Face. Repository previews stay in the original language.

## Claude and ChatGPT

Paste the public URL into the builder or insert `sharing.sh/` right after `https://`. The server supplies Discord components and X card tags. The app decides whether to display them.

| Public link | Preview when the source is available |
| --- | --- |
| `claude.ai/artifact/…` or `claude.ai/public/artifacts/…` | Title, description and Claude's screenshot when available |
| `chatgpt.com/s/cx_…` | Chat title and up to six lines from the first answer |
| `chatgpt.com/share/…` or `chatgpt.com/canvas/shared/…` | The title that ChatGPT publishes |
| `name.account.chatgpt.site/` | Page title, description and a cover image hosted on that Site |

Share the published Site to let someone use the app. Only the homepage on the default domain is supported. For a cover image, set `og:image` to an image on that origin.

In our tests, `chatgpt.com` returned HTTP 403 to Cloudflare Workers. In that case sharing.sh redirects the chat crawler to the original, so Discord may say “Check out this chat.” The standalone Rust server could read the same public chats. Published Sites use a separate domain and worked on Cloudflare.

The server reads public metadata or the public chat response without signing in. The answer excerpt skips progress updates, tools and file changes. Chat titles can contain the start of your prompt. Check the title and first answer before sharing. A chat app may retain its preview after you unshare the original.

## Translations

Choose **Translate preview** before copying a link, or put one or two [language codes](../assets/languages.txt) after the domain.

- [sharing.sh/en/p/CmUv48DLvxd?i=2](https://sharing.sh/en/p/CmUv48DLvxd?i=2) shows an English caption with the second photo.
- [sharing.sh/sv,es/x/jack/20](https://sharing.sh/sv,es/x/jack/20) shows Swedish first, then Spanish. Both share the same media and counts.
- [sharing.sh/sv/jNQXAC9IVRw?t=5](https://sharing.sh/sv/jNQXAC9IVRw?t=5) translates the title. The video keeps its original audio and starts at 0:05.

Only previews with language codes use Google Translate. If X or Bluesky lists one language and it matches the request, the server skips the translation request for that language. For example, an English post shared with `/en,es/` only needs a Spanish translation.

For each translation the server masks links, @mentions and hashtags and sends up to 2,000 bytes of the public caption, answer excerpt or title for automatic language detection. Quoted posts keep their original wording. Long posts share the available space between languages. Opening the link still takes you straight to the original.

The keyless Google endpoint can rate-limit requests. If one translation fails, the preview shows the other. If neither succeeds, it shows the original. The Worker caches successful translations for an hour and incomplete results for a minute. The standalone server caches both for five minutes.

## How posts fit in Slack

Slack’s compact preview can hide the description. For X, Instagram, TikTok and Bluesky, the headline carries the post text and the source line shows the author and platform. If you request two translations, the first available one leads the card.

[Slack’s crawler](https://api.slack.com/robots) also gets a longer description with available counts, quoted text and translations. A selected photo or video takes priority over quoted media. Slack decides how much to show.

## How posts fit in Discord

[Discord limits custom previews](https://docs.discord.com/developers/link-previews/component-embeds) to 3,000 bytes and ten gallery items. For longer posts, the server keeps the media and as many complete links as fit. **Read full post** opens the rest. X and Bluesky cards also link to quoted posts when available.

On X, Instagram, TikTok and Bluesky, Discord shows public counts below the post as text. For example, `610 likes · 27 replies · 20 reposts · 5 quotes · 195 bookmarks · 41.5K views`. Missing counts stay hidden. [X omits views on some posts](https://help.x.com/en/using-x/view-counts), including older ones.

[Discord hides the description on video players](https://docs.discord.com/developers/link-previews/overview#preview-layouts), so the YouTube title includes available views and likes. A long title may end in an ellipsis to fit Discord's 70-byte limit. With two languages, the titles get priority and counts use any space left over. Other chat apps get counts in the description.

## Instagram videos in Telegram

Telegram often fails to play Instagram videos from a preview page, so its crawler is redirected to the video file. The video plays in the chat without the caption or counts. Photos, links with language codes and videos over 15 MB keep the usual card. So does any video whose size can't be checked.

## Where the data comes from

- **X** supplies the post, quoted text, media links and available counts through its [embedded post widget](https://docs.x.com/x-for-websites/embedded-posts/overview). On a cache miss, sharing.sh loads the widget with the post ID. X may provide only an excerpt of a long post or quote. If the widget stalls or fails, sharing.sh can recover the caption, one quote and media from [X’s oEmbed response](https://docs.x.com/x-for-websites/oembed-api) and its public video player. Counts may be missing. The public X page can still supply text or video if those requests fail or return only part of the post. [Standalone servers](self-hosting.md#settings) also read from X directly.
- **Instagram** supplies captions, media and counts through its public embed. If that fails, the server checks the post's Open Graph tags.
- **TikTok** supplies captions, photos, the video cover and counts in its public post page. TikTok only serves video files to its own player, so chat apps show a still and the link opens the video. If TikTok withholds a post or blocks the server, sharing.sh redirects to the original.
- **YouTube** supplies the title and thumbnail through oEmbed. The server also checks the watch page for a description, likes and views. If that takes longer than 1.8 seconds, the player still works without counts.
- **Reddit** supplies the post title and subreddit through oEmbed. If Reddit blocks or rate-limits a host such as Cloudflare Workers, sharing.sh redirects to the original post.
- **SoundCloud** supplies artwork, titles and artist credits through oEmbed. A parallel request checks the same public page for the full duration, release date, genre, label, credits, follower count and available plays, likes, reposts and comments. When no release date is available, **Posted** shows SoundCloud’s displayed date or, if missing, the date the item was created. Albums and playlists show up to five linked tracks in their original order on Discord. If the set has no artwork, the card can use a public track’s cover. When only oEmbed is available, sharing.sh retries the full details after a minute.
- **Bluesky** publishes posts, attachments and counts through its public API.

Browsers follow a [local or server redirect](redirects.md). Chat crawlers get HTML with Open Graph tags. The original platforms serve photos and videos directly in most cases. When the X widget fails, sharing.sh can combine the public player’s video and audio into an MP4 for clips up to 90 seconds and 10 MiB. Longer clips or unsupported streams may show a still image instead.

Share only public URLs. The path identifies the post and may appear in server logs.

## Missing or stale previews

The `/link` endpoint checks the URL format without fetching the post. The builder starts a separate preview request when you copy, preview or share. It follows one redirect for `on.soundcloud.com`, `vm.tiktok.com`, `vt.tiktok.com`, `tiktok.com/t/...` and Reddit `/r/.../s/...` app links and rejects private SoundCloud links with a secret token. The server never signs in, so private posts have no preview. Deleted posts and rate limits can also prevent a preview.

The server normally caches metadata for five minutes and failed lookups for 15 seconds. On sharing.sh, an oEmbed fallback, an Open Graph-only X fallback or a failed X lookup leaves the usual preview cache empty so the next request can try the widget again. During a failure, sharing.sh can reuse media links for up to 30 minutes if X still shows the same post, author and attachment link. The server caches assembled MP4s for five minutes. The standalone server retries text-only X fallbacks after one minute. Both retry YouTube previews missing both counts after one minute. Chat apps may keep previews longer. To see what the server returns, [request the link as a crawler](self-hosting.md#check-a-deployment) or use the [Discord Embed Debugger](https://discord.com/developers/embeds).
