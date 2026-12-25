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

In Discord, the name, owner, license and description of a repository are ordinary text, so they stay readable on a phone. The image below shows what text can’t: stars, forks, commits and contributors, a graph of the commits, up to three faces and the languages. The image has the same size for small and large repositories.

The graph shows each week of the past year. A repository with commits in fewer than four of those weeks shows its history from the first commit to the last instead, or its latest commits, 500 at most. The server reads those dates [the way Git does](https://git-scm.com/docs/pack-protocol), without downloading any files.

Buttons under a GitHub or Hugging Face preview open its parts, such as releases, open issues, pull requests or the first useful chapter of the README. Discord allows 512 characters in a button’s address, so longer links have none.

Repositories with a custom social preview on GitHub keep that image. Discord shows the available counts, license and top languages below the artwork. For example, [frame-rust](https://sharing.sh/gh/aliumutidiz/frame-rust) shows the project’s own screenshot.

The accent follows GitHub’s color for the most-used language. If GitHub reports no language, the accent stays mint. The language bar shows the proportions and labels as many languages as fit.

GitHub [does not count Blood yet](https://github.com/github-linguist/linguist/pull/8427), so the server adds it. When a repository’s page mentions Blood, it reads the file sizes from [GitHub’s API](https://docs.github.com/en/rest/git/trees) and the marks in `.gitattributes`. Copied, generated and example files do not count. A project that files its `.blood` files under another language, such as `linguist-language=Rust`, gets them back as Blood. If the API does not answer, the bar shows what GitHub reports.

Slack and other apps get a cover with the owner’s avatar, name, description, default branch and license above the counts and languages. The image description lists them too. Discord’s phone app puts an **ALT** button over the lower left corner of an image, so cards for Discord keep only the logo there. GitHub caps large issue and pull request counts at **5K+**.

A cover leaves out the name and description if they are too long or use characters the image fonts can’t draw.

Discord and Slack can display a PNG drawn from the public content. Short selections include a few surrounding lines in gray. In Discord, **Raw** opens the file for copying, **Blame** shows who changed the selected lines, and **History** opens the file’s commits. If a snippet contains characters the bundled fonts can't draw, the preview keeps it as text.

A file preview shows the first 12 lines, or up to 18 selected ones. Lines beyond the first 256 KB of a file stay a link. A click always opens the full selection. GitHub previews never go to the translation service.

The server reads the same public pages as a visitor who is not signed in. It reads a file once for all line selections and draws a card only when a chat app asks for it. Opening a share link needs neither. When GitHub withholds a part, the preview has fewer facts, and without the page it is just the link.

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

In our tests, `chatgpt.com` returned HTTP 403 to Cloudflare Workers. In that case sharing.sh redirects the chat crawler to the original, so Discord may say “Check out this chat.” A server elsewhere can read the same public chats. Published Sites use a separate domain and worked on Cloudflare.

The server reads public metadata or the public chat response without signing in. The answer excerpt skips progress updates, tools and file changes. Chat titles can contain the start of your prompt. Check the title and first answer before sharing. A chat app may retain its preview after you unshare the original.

## Translations

Choose **Translate preview** before copying a link, or put one or two [language codes](../assets/languages.txt) after the domain.

- [sharing.sh/en/p/CmUv48DLvxd?i=2](https://sharing.sh/en/p/CmUv48DLvxd?i=2) shows an English caption with the second photo.
- [sharing.sh/sv,es/x/jack/20](https://sharing.sh/sv,es/x/jack/20) shows Swedish first, then Spanish. Both share the same media and counts.
- [sharing.sh/sv/jNQXAC9IVRw?t=5](https://sharing.sh/sv/jNQXAC9IVRw?t=5) translates the title. The video keeps its original audio and starts at 0:05.

Only previews with language codes use Google Translate. If X or Bluesky lists one language and it matches the request, the server skips the translation request for that language. For example, an English post shared with `/en,es/` only needs a Spanish translation.

For each translation the server masks links, @mentions and hashtags and sends up to 2,000 bytes of the public caption, answer excerpt or title for automatic language detection. Quoted posts keep their original wording. Long posts share the available space between languages. Opening the link still takes you straight to the original.

The keyless Google endpoint can rate-limit requests. If one translation fails, the preview shows the other. If neither succeeds, it shows the original.

## How posts fit in Slack

Slack’s compact preview can hide the description. For X, Instagram, TikTok and Bluesky, the headline carries the post text and the source line shows the author’s name, handle and platform. The headline gets one line, so the description repeats a longer text in full. If you request two translations, the first available one leads the card.

[Slack’s crawler](https://api.slack.com/robots) also gets a longer description with available counts, quoted text and translations. A selected photo or video takes priority over quoted media. Slack decides how much to show.

X stores GIFs as silent videos. For Discord and Slack the server turns them into real GIFs, up to 480 pixels wide and ten frames per second, so they play on their own and loop. Telegram loops the silent video by itself. GIFs on Bluesky are real GIFs already. The standalone server cannot convert them and shows the video.

For X videos, the counts start with the length, such as `3:44 video`. A video that fades in has an almost black poster on X. Slack and other apps that show a still then get a frame from up to five seconds in. Discord plays the video itself. [Standalone servers](self-hosting.md) keep the poster.

## How posts fit in Discord

[Discord limits custom previews](https://docs.discord.com/developers/link-previews/component-embeds) to 3,000 bytes and ten gallery items. For longer posts, the server keeps the media and as many complete links as fit. **Read full post** opens the rest. X and Bluesky cards also link to quoted posts when available.

On X, Instagram, TikTok and Bluesky, Discord shows public counts below the post as text. For example, `90 likes · 3 replies · 8 reposts · 0 quotes · 5 bookmarks` on Bluesky. X usually gives likes and replies only. Missing counts stay hidden.

[Discord hides the description on video players](https://docs.discord.com/developers/link-previews/overview#preview-layouts), so the YouTube title includes available views and likes. A long title may end in an ellipsis to fit Discord's 70-byte limit. With two languages, the titles get priority and counts use any space left over. Other chat apps get counts in the description.

## Instagram videos in Telegram

Telegram often fails to play Instagram videos from a preview page, so its crawler is redirected to the video file. The video plays in the chat without the caption or counts. Photos, links with language codes and videos over 15 MB keep the usual card. So does any video whose size can't be checked.

## Where the data comes from

- **X** supplies the post, quoted text, media links and available counts through its [embedded post widget](https://docs.x.com/x-for-websites/embedded-posts/overview). X may provide only an excerpt of a long post or quote. When the widget is slow or fails, [X’s oEmbed response](https://docs.x.com/x-for-websites/oembed-api) and the public X page supply the text, one picture, a quoted post and the number of replies. The server asks the widget again right after answering and shows the shorter preview for at most a minute. [Standalone servers](self-hosting.md#settings) use only the pages.
- **Instagram** supplies captions, media and counts through its public embed. If that fails, the server checks the post's Open Graph tags.
- **TikTok** supplies captions, photos, the video cover and counts in its public post page. TikTok only serves video files to its own player, so chat apps show a still and the link opens the video. If TikTok withholds a post or blocks the server, sharing.sh redirects to the original.
- **YouTube** supplies the title and thumbnail through oEmbed. The server also checks the watch page for a description, likes and views. If that takes longer than 1.8 seconds, the player still works without counts.
- **Reddit** supplies the post title and subreddit through oEmbed. If Reddit blocks or rate-limits a host such as Cloudflare Workers, sharing.sh redirects to the original post.
- **SoundCloud** supplies artwork, titles and artist credits through oEmbed. A parallel request checks the same public page for the full duration, release date, genre, label, credits, follower count and available plays, likes, reposts and comments. When no release date is available, **Posted** shows SoundCloud’s displayed date or, if missing, the date the item was created. Albums and playlists show up to five linked tracks in their original order on Discord. If the set has no artwork, the card can use a public track’s cover.
- **Bluesky** publishes posts, attachments and counts through its public API.

Browsers follow a [local or server redirect](redirects.md). Chat crawlers get HTML with Open Graph tags. The original platforms serve photos and videos directly.

Share only public URLs. The path identifies the post and may appear in server logs.

## Missing or stale previews

The `/link` endpoint checks the URL format without fetching the post. The builder starts a separate preview request when you copy, preview or share. It follows one redirect for `on.soundcloud.com`, `vm.tiktok.com`, `vt.tiktok.com`, `tiktok.com/t/...` and Reddit `/r/.../s/...` app links and rejects private SoundCloud links with a secret token. The server never signs in, so private posts have no preview. Deleted posts and rate limits can also prevent a preview.

The server keeps most previews for five minutes, papers for longer, and incomplete previews and failed lookups for a shorter time. For an hour after that it still answers with the old preview while it fetches a new one. Chat apps may keep previews longer. To see what the server returns, [request the link as a crawler](self-hosting.md#check-a-deployment) or use the [Discord Embed Debugger](https://discord.com/developers/embeds).
