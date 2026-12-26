#!/usr/bin/env python3
"""Check the files, short links, redirects and previews of a running site."""
import argparse
import contextlib
import html
import json
import http.client
import re
import time
from urllib.parse import urlsplit

VISITOR = "Sharing"
CRAWLERS = "Discordbot/2.0", "Slackbot-LinkExpanding 1.0 (+https://api.slack.com/robots)"
FILES = {
    "/": "text/html",
    "/developers": "text/html",
    "/languages.txt": "text/plain",
    "/parser.wasm.js": "text/javascript",
    "/right-click.zip": "application/zip",
}
SHORTENED = {
    "https://youtu.be/jNQXAC9IVRw?si=discard&t=5": "/jNQXAC9IVRw?t=5",
    "https://github.com/anomalyco/thorn/blob/dev/cli%2Fui.blood#L21-L23": "/gh/anomalyco/thorn/b/dev/cli/ui.blood?L21-L23",
    "https://huggingface.co/Qwen/Qwen4-35B-A3B?utm_source=chat": "/hf/Qwen/Qwen4-35B-A3B",
    "/sv,es/https://x.com/jack/status/20?s=19": "/sv,es/x/jack/20",
}
CLICKS = {
    "/x.com/jack/status/20?ref=discard": "https://x.com/jack/status/20",
    "/sv,es/x/jack/20": "https://x.com/jack/status/20",
    "/gh/anomalyco/thorn/b/dev/cli/ui.blood?L21-L23": "https://github.com/anomalyco/thorn/blob/dev/cli/ui.blood#L21-L23",
    "/hf/Qwen/Qwen4-35B-A3B": "https://huggingface.co/Qwen/Qwen4-35B-A3B",
    "/jNQXAC9IVRw?t=5": "https://www.youtube.com/watch?v=jNQXAC9IVRw&t=5s",
}
PREVIEWS = {
    "x": ("/x/SpaceX/1845442658397049011", ["Mechazilla has caught", ".mp4"]),
    "youtube": ("/jNQXAC9IVRw?t=5", ["Me at the zoo", "https://www.youtube.com/embed/jNQXAC9IVRw?start=5"]),
    "repository": ("/gh/rust-lang/rust", ["stars", "Rust ", "/card/"]),
    "code": ("/gh/anomalyco/thorn/b/dev/cli/ui.blood?L21-L23", ["Lines 21–23", "/card/"]),
    "model": ("/hf/Qwen/Qwen4-35B-A3B", ["parameters", "downloads", "/card/"]),
}

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--url", default="https://sharing.sh")
parser.add_argument("--commit", help="wait until the site serves this commit")
parser.add_argument("--version", help="ask for this version of the Worker, which may have no visitors yet")
parser.add_argument("--previews", nargs="*", choices=PREVIEWS, default=PREVIEWS, help="which must work, all by default")
parser.add_argument("--working", action="store_true", help="only print which previews work")
options = parser.parse_args()
url = urlsplit(options.url)
connect = http.client.HTTPSConnection if url.scheme == "https" else http.client.HTTPConnection


def ask(path, agent=VISITOR, body=None):
    headers = {"User-Agent": agent}
    if options.version:
        headers["Cloudflare-Workers-Version-Overrides"] = f'sharing-is-caring="{options.version}"'
    with contextlib.closing(connect(url.netloc, timeout=20)) as client:
        client.request("POST" if body else "GET", path, body, headers)
        response = client.getresponse()
        return response, response.read()


def expect(what, found, wanted):
    if found != wanted:
        raise SystemExit(f"{what} gave {found!r}, expected {wanted!r}")


def wait_for(commit):
    deadline = time.monotonic() + 30
    while True:
        response, body = ask("/version.txt")
        if response.status == 200 and body.decode().strip() == commit:
            return
        if time.monotonic() > deadline:
            raise SystemExit(f"The site does not serve {commit}")
        time.sleep(2)


def problems(name):
    path, needles = PREVIEWS[name]
    for agent in CRAWLERS:
        try:
            response, body = ask(path, agent)
            page = html.unescape(body.decode("utf-8", "replace"))
            missing = [needle for needle in needles if needle not in page]
            if missing:
                yield f"{path} gave status {response.status} without {', '.join(missing)} to {agent}"
            for card in set(re.findall(r'og:image" content="https?://[^/"]+(/card/[^"]+)', page)):
                response, image = ask(card, agent)
                if not image.startswith(b"\x89PNG"):
                    yield f"{card} gave status {response.status} and no image"
        except (OSError, http.client.HTTPException) as error:
            yield f"{path} failed for {agent}: {error!r}"


if options.working:
    print(*[name for name in PREVIEWS if not any(problems(name))])
    raise SystemExit
if options.commit:
    wait_for(options.commit)
for path, mime in FILES.items():
    response, _ = ask(path)
    expect(path, (response.status, response.headers.get_content_type()), (200, mime))
expect("/healthz", ask("/healthz")[1], b"ok\n")
for link, path in SHORTENED.items():
    expect(link, ask("/link", body=link)[1].decode(), path)
for link, path in SHORTENED.items():
    shared = urlsplit(ask("/api/link", body=link)[1].decode().strip())
    expect("/api/link " + link, (bool(shared.netloc), shared._replace(scheme="", netloc="").geturl()), (True, path))
response, answer = ask("/api/link?url=https://example.org/a")
expect("/api/link", (response.status, json.loads(answer)["error"]["code"]), (400, "unsupported_url"))
for path, target in CLICKS.items():
    response, _ = ask(path)
    expect(path, (response.status, response.headers["Location"]), (307, target))
    expect(path, (response.headers["Vary"], response.headers["Cache-Control"]), ("User-Agent", "private, max-age=86400"))
for path, body, status in (("/link", "https://example.org/a", 400), ("/link", None, 405), ("/badlink", None, 404), ("/discord", "{}", 401)):
    expect(path, ask(path, body=body)[0].status, status)
print("The files, short links and redirects work.")

# https://developers.cloudflare.com/workers/versions-and-deployments/gradual-deployments/with-durable-objects/
wanted = [name for name in options.previews if name != "x" or not options.version]
broken = [problem for name in wanted for problem in problems(name)]
if broken:
    raise SystemExit("\n".join(broken))
print("These previews work:", *wanted)
