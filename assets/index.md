# Sharing is Caring

[Sharing is Caring](https://sharing.sh/) makes short links for public posts on X, Instagram, YouTube, Bluesky, Reddit, SoundCloud, GitHub, Hugging Face, Claude and ChatGPT. A chat app can show a preview of the post. People who open the link go to the original site.

## Make a link without an API call

Insert `sharing.sh/` after `https://` in the original URL. For example, `https://x.com/jack/status/20` becomes `https://sharing.sh/x.com/jack/status/20`.

For a shorter link, paste the original URL into the [link builder](https://sharing.sh/) or call the API.

## Make a short link with the API

Send one public URL as plain text. Keep the query string so the parser can preserve a video start time or photo selection. No API key is required.

```sh
curl -fsS https://sharing.sh/link \
  -H 'Content-Type: text/plain' \
  --data-binary 'https://youtu.be/jNQXAC9IVRw?si=discard&t=1m5s'
```

The response body is `/jNQXAC9IVRw?t=65`. Prepend `https://sharing.sh` and share the complete link as plain text. In this example the result is `https://sharing.sh/jNQXAC9IVRw?t=65`.

| Original URL | Response path |
| --- | --- |
| `https://x.com/jack/status/20?s=19` | `/x/jack/20` |
| `https://www.instagram.com/p/CmUv48DLvxd/?img_index=2` | `/p/CmUv48DLvxd?i=2` |
| `https://youtu.be/jNQXAC9IVRw?t=1m5s` | `/jNQXAC9IVRw?t=65` |
| `https://bsky.app/profile/bsky.app/post/3n4dna47nzk2g` | `/b/bsky.app/3n4dna47nzk2g` |
| `https://www.reddit.com/r/Physics/comments/173399/` | `/rd/173399` |
| `https://soundcloud.com/forss/flickermood` | `/sc/forss/flickermood` |
| `https://github.com/anomalyco/thorn/blob/dev/cli/ui.blood#L21-L23` | `/gh/anomalyco/thorn/b/dev/cli/ui.blood?L21-L23` |
| `https://huggingface.co/Qwen/Qwen4-35B-A3B` | `/hf/Qwen/Qwen4-35B-A3B` |

Share only public SoundCloud tracks and playlists. For `on.soundcloud.com` and Reddit `/r/.../s/...` app links, the server follows one redirect without reading the post body and returns HTTP 503 if the site is unreachable.

For GitHub, keep line ranges and comment anchors in the input. The API converts `#L21-L23` to `?L21-L23` so chat crawlers see the selection. Share the pull request for a summary or its `/files` URL for a diff. GitHub previews always use the original language. Only share public code.

For Hugging Face, send the public Hub URL, such as `https://huggingface.co/Qwen/Qwen4-35B-A3B`. Keep the `/datasets/`, `/spaces/` or `/papers/` path when present. File and row links preview the repository and open the selection. Repository previews stay in the original language.

For an app, use the public Claude Artifact or the homepage of the published ChatGPT Site on `name.account.chatgpt.site`. Shared ChatGPT conversations and Canvas links open the original, but may show a generic preview when hosted on Cloudflare. If the server can read a public chat, the preview can include the first answer. Do not send private chat or editor links.

For a translated preview, prefix the request body with one or two [language codes](/languages.txt). Sending `/sv,es/https://x.com/jack/status/20` returns `/sv,es/x/jack/20`. A chat app requesting that link gets Swedish and Spanish in that order. Google Translate receives the public caption, answer excerpt or YouTube title only when a translated preview needs it. If translation fails, the original is available. Clicks always open the original.

The API accepts a UTF-8 text body up to 4,096 bytes. It returns HTTP 200 with a relative path, HTTP 400 for an empty or unsupported URL, or HTTP 413 for a larger body. Send the URL itself without JSON quotes or a form field name.

## Check a preview

Send a public share path such as `/x/jack/20` as a plain text body to `POST /preview`. It fetches the post and returns JSON with a `component` field. The builder uses the same component as Discord, or an approximation with the thumbnail for YouTube players. The response is HTTP 404 when no preview is available. You can still share the path. Copying, sharing and opening the Discord preview in the builder all request this endpoint.

For a SoundCloud track, open **Discord preview**, choose **SoundCloud player**, then **Copy for Discord**. Paste the whole message into chat. It includes the track details and original SoundCloud link so Discord can show the player when available. The API returns this text in `discord_message` for individual tracks. **Copy link** still gives you a short link with a rich card. Albums and playlists keep their tracklists.

## What happens when someone opens a link?

Shortening a link checks its format. It does not fetch the post or verify access. The path identifies the post, so anyone with the link can see which post you shared. Only send public URLs.

Browsers get an HTTP 307 redirect to the original post. For YouTube, chat crawlers receive the official player URL with the requested start time and a thumbnail. Discord can play eligible videos inline. YouTube serves the video. For X, Instagram and Bluesky, Discord can show a gallery and play direct video files. Private, deleted or rate-limited posts may have no preview.

See the [OpenAPI description](/openapi.json) or [run your own copy](https://github.com/notes-supply/sharing-is-caring).
