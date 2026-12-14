#!/usr/bin/env python3
"""Read-only checks against production. Pass --previews to include external providers."""
import argparse
import hashlib
import http.client
from pathlib import Path


def verify():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--previews", action="store_true", help="check X and YouTube previews")
    options = parser.parse_args()
    client = http.client.HTTPSConnection("sharing.sh", timeout=20)

    def check(path, status, *, body=None, agent="Spelter", expected=None, location=None, mime=None):
        client.request("POST" if body else "GET", path, body, {"User-Agent": agent})
        response = client.getresponse()
        data = response.read()
        if response.status != status:
            raise SystemExit(f"{path} returned {response.status}, expected {status}")
        if expected is not None and data != expected:
            raise SystemExit(f"{path} returned different bytes")
        if location and response.getheader("Location") != location:
            raise SystemExit(f"{path} returned a different redirect")
        if mime and response.headers.get_content_type() != mime:
            raise SystemExit(f"{path} returned the wrong content type")
        return data

    expected = (Path(__file__).resolve().parents[1] / "assets/index.html").read_bytes()
    # Report response metadata only. An error document may contain user data.
    for agent in (None, "Spelter"):
        headers = {"Accept-Encoding": "identity", "Cache-Control": "no-cache"}
        if agent:
            headers["User-Agent"] = agent
        client.request("GET", "/", headers=headers)
        response = client.getresponse()
        data = response.read()
        digest = hashlib.sha256(data).hexdigest()
        print(f"Homepage HTTP {response.status}, {response.headers.get_content_type()}, "
              f"{len(data)} bytes, SHA-256 {digest}, "
              f"cache {response.getheader('CF-Cache-Status')}, "
              f"edge {response.getheader('CF-Ray', '').split('-')[-1]}, "
              f"challenge {response.getheader('CF-Mitigated')}, "
              f"analytics {b'static.cloudflareinsights.com/beacon' in data}")
        if agent and (response.status != 200 or data != expected):
            raise SystemExit(f"Expected {len(expected)} homepage bytes, SHA-256 {hashlib.sha256(expected).hexdigest()}")
    check("/healthz", 200, expected=b"ok\n")
    check("/x.com/jack/status/20?ref=discard", 307, location="https://x.com/jack/status/20")
    check("/link", 200, body="https://youtu.be/jNQXAC9IVRw?si=discard&t=5", expected=b"/jNQXAC9IVRw?t=5")
    check("/link", 400, body="https://example.org/unsupported")
    check("/link", 405)
    check("/badlink", 404)
    print("Verified HTTPS, health, redirects, shortening and error responses.")
    if options.previews:
        page = check("/x/20", 200, agent="Discordbot/2.0", mime="text/html")
        if b"discord:component-embed" not in page:
            raise SystemExit("/x/20 has no Discord preview")
        check("/jNQXAC9IVRw?t=5", 307,
              location="https://www.youtube.com/watch?v=jNQXAC9IVRw&t=5s")
        for agent in ("Discordbot/2.0", "Slackbot"):
            page = check("/jNQXAC9IVRw?t=5", 200, agent=agent, mime="text/html")
            if b'property="og:video:url" content="https://www.youtube.com/embed/jNQXAC9IVRw?start=5"' not in page:
                raise SystemExit(f"{agent} preview has no timestamped YouTube player URL")
            if b"discord:component-embed" in page:
                raise SystemExit("YouTube preview contains a gallery instead of the player")
        print("Verified the X preview, browser redirect and YouTube player metadata for Discord and Slack.")
    client.close()


if __name__ == "__main__":
    verify()
