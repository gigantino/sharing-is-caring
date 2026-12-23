#!/usr/bin/env python3
"""Check production or the local Worker provided by Wrangler."""
import argparse
import http.client
import os
import re
import time
from pathlib import Path
from urllib.parse import urlsplit


def verify():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--local", action="store_true", help="use the loopback Worker from Wrangler dev")
    parser.add_argument("--previews", action="store_true", help="check GitHub, Hugging Face, X and YouTube previews")
    parser.add_argument("--commit", help="wait until the site serves this commit")
    options = parser.parse_args()
    if options.local:
        url = urlsplit(os.environ["SITE_URL"])
        if url.scheme != "http" or url.hostname != "127.0.0.1" or not url.port:
            raise SystemExit("Expected a loopback Worker URL from Wrangler")
        client = http.client.HTTPConnection(url.hostname, url.port, timeout=20)
    else:
        client = http.client.HTTPSConnection("sharing.sh", timeout=20)

    def check(path, status, *, body=None, agent="Sharing", expected=None, location=None, mime=None):
        client.request("POST" if body else "GET", path, body, {"User-Agent": agent})
        response = client.getresponse()
        data = response.read()
        statuses = status if isinstance(status, tuple) else (status,)
        if response.status not in statuses:
            raise SystemExit(f"{path} returned {response.status}, expected {' or '.join(map(str, statuses))}")
        if expected is not None and data != expected:
            raise SystemExit(f"{path} returned different bytes")
        if location and response.getheader("Location") != location:
            raise SystemExit(f"{path} returned a different redirect")
        if location and (response.getheader("Cache-Control") != "private, max-age=86400"
                         or "user-agent" not in response.getheader("Vary", "").lower()):
            raise SystemExit(f"{path} has the wrong redirect cache policy")
        if mime and response.headers.get_content_type() != mime:
            raise SystemExit(f"{path} returned the wrong content type")
        return data

    if options.commit:
        deadline = time.monotonic() + 30
        while True:
            client.request("GET", "/version.txt", headers={"User-Agent": "Sharing"})
            response = client.getresponse()
            served = response.read().decode("utf-8", "replace").strip()
            if response.status == 200 and served == options.commit:
                break
            if time.monotonic() > deadline:
                raise SystemExit(f"The site does not serve {options.commit}")
            time.sleep(2)
    home = check("/", 200, mime="text/html")
    check("/healthz", 200, expected=b"ok\n")
    check("/x.com/jack/status/20?ref=discard", 307, location="https://x.com/jack/status/20")
    check("/link", 200, body="https://youtu.be/jNQXAC9IVRw?si=discard&t=5", expected=b"/jNQXAC9IVRw?t=5")
    code = "/gh/anomalyco/thorn/b/dev/cli/ui.blood?L21-L23"
    check("/link", 200, body="https://github.com/anomalyco/thorn/blob/dev/cli%2Fui.blood#L21-L23",
          expected=code.encode())
    check(code, 307, location="https://github.com/anomalyco/thorn/blob/dev/cli/ui.blood#L21-L23")
    model_id = "Qwen/Qwen4-35B-A3B"
    model = f"/hf/{model_id}"
    source = f"https://huggingface.co/{model_id}"
    if f'data-link="{source}"'.encode() not in home:
        raise SystemExit("Missing Hugging Face example")
    check("/link", 200, body=f"{source}?utm_source=chat", expected=model.encode())
    check(model, 307, location=source)
    check("/languages.txt", 200, mime="text/plain")
    check("/link", 200, body="/sv,es/https://x.com/jack/status/20?s=19", expected=b"/sv,es/x/jack/20")
    check("/sv,es/x/jack/20", 307, location="https://x.com/jack/status/20")
    check("/x/jack/20", 307, location="https://x.com/jack/status/20")
    check("/jNQXAC9IVRw?t=5", 307, agent="Mozilla/5.0 (Linux; Android 13) Mobile",
          location="https://m.youtube.com/watch?v=jNQXAC9IVRw&t=5s")
    check("/jNQXAC9IVRw?t=5", 307, location="https://www.youtube.com/watch?v=jNQXAC9IVRw&t=5s")
    check("/link", 400, body="https://example.org/unsupported")
    check("/link", 405)
    check("/badlink", 404)
    print("Verified the homepage, health, redirects, shortening and error responses.")
    if not options.local:
        links = ("/gh/notes-supply/sharing-is-caring", model, "/jNQXAC9IVRw")
        if not any([check(path, (200, 307), agent="Discordbot/2.0") for path in links]):
            raise SystemExit("None of the GitHub, Hugging Face and YouTube links has a preview")
        print("Verified that previews work.")
        if (Path(__file__).parents[1] / "widget/wrangler.toml").exists():
            check("/media/x/ext_tw_video/1/0000000000000000.mp4", (429, 502))
            print("Verified that the second Worker responds.")
    if options.previews:
        page = check("/x/jack/20", 200, agent="Discordbot/2.0", mime="text/html")
        if b"discord:component-embed" not in page:
            raise SystemExit("/x/jack/20 has no Discord preview")
        slack = "Slackbot-LinkExpanding 1.0 (+https://api.slack.com/robots)"
        page = check("/x/jack/20", 200, agent=slack, mime="text/html")
        if (b'property="og:title" content="just setting up my twttr"' not in page
                or 'property="og:site_name" content="@jack · X"'.encode() not in page
                or b"discord:component-embed" in page):
            raise SystemExit("/x/jack/20 has the wrong Slack preview")
        repo = "/gh/notes-supply/sharing-is-caring"
        images = []
        for agent, root in (("Discordbot/2.0", "/card/v5/discord"), (slack, "/card/v5")):
            image = f"{root}/gh/anomalyco/thorn/b/dev/cli/ui.blood.png?L21-L23"
            card = f"{root}{repo}.png"
            page = check(repo, 200, agent=agent, mime="text/html")
            version = re.search(re.escape(card.encode()) + rb"\?r=[0-9a-f]{16}", page)
            if not version or not all(token in page for token in (b"commits", b"open PR", b"Rust ")):
                raise SystemExit(f"{agent} preview lost the GitHub repository stats")
            if b"contributor" not in page and b"including anonymous" not in page:
                raise SystemExit(f"{agent} preview lost the GitHub contributor count")
            repo_image = version.group().decode()
            if agent == "Discordbot/2.0" and b"[README](" not in page:
                raise SystemExit("Missing GitHub README shortcut")
            page = check(model, 200, agent=agent, mime="text/html")
            version = re.search(re.escape(f"{root}{model}.png".encode()) + rb"\?r=[0-9a-f]{16}", page)
            if not version or b"parameters" not in page or b"downloads" not in page:
                raise SystemExit(f"{agent} preview lost the Hugging Face model stats")
            if agent == "Discordbot/2.0" and f"[Community]({source}/discussions)".encode() not in page:
                raise SystemExit("Missing Hugging Face community shortcut")
            images.extend((image, repo_image, version.group().decode()))
            page = check(code, 200, agent=agent, mime="text/html")
            if (image.encode() not in page or "Lines 21–23".encode() not in page
                    or (b"discord:component-embed" in page) != (agent == "Discordbot/2.0")):
                raise SystemExit(f"{agent} preview lost the GitHub selection")
            page = check("/jNQXAC9IVRw?t=5", 200, agent=agent, mime="text/html")
            if b'property="og:video:url" content="https://www.youtube.com/embed/jNQXAC9IVRw?start=5"' not in page:
                raise SystemExit(f"{agent} preview has no timestamped YouTube player URL")
            if b"discord:component-embed" in page:
                raise SystemExit("YouTube preview contains a gallery instead of the player")
        for path in images:
            if not check(path, 200, mime="image/png").startswith(b"\x89PNG\r\n\x1a\n"):
                raise SystemExit(f"{path} returned an invalid image")
        print("Verified GitHub and Hugging Face cards, X previews and YouTube player metadata for Discord and Slack.")
    client.close()


if __name__ == "__main__":
    verify()
