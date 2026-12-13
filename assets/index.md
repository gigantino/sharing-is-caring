# Sharing is Caring

[Sharing is Caring](https://sharing.sh/) makes short links for public posts on X, Instagram, YouTube and Bluesky. A chat app can show a preview of the post. People who open the link go to the original site.

## Make a link without an API call

For X, Instagram and Bluesky, insert `sharing.sh/` after `https://` in the original URL. For example, `https://x.com/jack/status/20` becomes `https://sharing.sh/x.com/jack/status/20`.

For a shorter link, paste the original URL into the [link builder](https://sharing.sh/) or call the API. For YouTube, the builder copies a direct `youtu.be` link so Discord can show its video player. You can paste an existing link from this site into the same form.

## Make a short link with the API

Send one public URL as plain text. Keep the query string so the parser can preserve a video start time or photo selection. No API key is required.

```sh
curl -fsS https://sharing.sh/link \
  -H 'Content-Type: text/plain' \
  --data-binary 'https://youtu.be/jNQXAC9IVRw?si=discard&t=1m5s'
```

The response body is `/jNQXAC9IVRw?t=65`. For YouTube, prepend `https://youtu.be` and share `https://youtu.be/jNQXAC9IVRw?t=65` as plain text. For X, Instagram and Bluesky, prepend `https://sharing.sh`.

| Original URL | Response path |
| --- | --- |
| `https://x.com/jack/status/20?s=19` | `/x/20` |
| `https://www.instagram.com/p/CmUv48DLvxd/?img_index=2` | `/p/CmUv48DLvxd?i=2` |
| `https://youtu.be/jNQXAC9IVRw?t=1m5s` | `/jNQXAC9IVRw?t=65` |
| `https://bsky.app/profile/bsky.app/post/3n4dna47nzk2g` | `/b/bsky.app/3n4dna47nzk2g` |

The API accepts a UTF-8 text body up to 4,096 bytes. It returns HTTP 200 with a relative path, HTTP 400 for an empty or unsupported URL, or HTTP 413 for a larger body. Send the URL itself without JSON quotes or a form field name.

## What happens when someone opens a link?

Shortening a link checks its format. It does not fetch the post or verify access. The path identifies the post, so anyone with the link can see which post you shared. Only send public URLs.

Browsers get an HTTP 307 redirect to the original post. YouTube delivers the video directly. Discord can show a static image if you prefix a YouTube URL with `sharing.sh/`. Some videos restrict embedding even with a direct link. For X, Instagram and Bluesky, Discord can show a gallery and play direct video files. Private, deleted or rate-limited posts may have no preview.

See the [OpenAPI description](/openapi.json) or [run your own copy](https://github.com/notes-supply/sharing-is-caring).
