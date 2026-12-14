"""Measure time to the redirect, excluding time on the destination site."""
import argparse
import math
import statistics
import subprocess

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("origin", nargs="?", default="https://sharing.sh")
parser.add_argument("--http3", action="store_true", help="use a curl build with HTTP/3 support")
parser.add_argument("--samples", type=int, default=24)
args = parser.parse_args()
paths = [
    ("/x/20", "https://x.com/i/status/20"),
    ("/sv,es/jNQXAC9IVRw?t=5", "https://www.youtube.com/watch?v=jNQXAC9IVRw&t=5s"),
    ("/p/CmUv48DLvxd?i=2", "https://www.instagram.com/p/CmUv48DLvxd/?img_index=2"),
    ("/b/bsky.app/3n4dna47nzk2g", "https://bsky.app/profile/bsky.app/post/3n4dna47nzk2g"),
    ("/x.com/jack/status/20?s=19", "https://x.com/jack/status/20"),
    ("/www.instagram.com/reel/Dg4LBFxBQFx/?cnvx=discard", "https://www.instagram.com/reel/Dg4LBFxBQFx/"),
]
if args.samples < 1:
    parser.error("samples must be positive")


def measure(cases):
    fields = "%{response_code} %{redirect_url} %{num_connects} %{http_version} %{time_starttransfer}\\n"
    command = ["curl", "-sS", "--fail-early", "--max-time", "10", "-A", "Mozilla/5.0", "-w", fields]
    if args.http3:
        command.append("--http3-only")
    for path, _ in cases:
        command.extend(["-o", "/dev/null", args.origin.rstrip("/") + path])
    lines = subprocess.check_output(command, text=True).splitlines()
    for (path, target), line in zip(cases, lines, strict=True):
        status, location, opened, version, elapsed = line.split()
        if status != "307" or location != target:
            raise SystemExit(f"Unexpected redirect for {path}: {line}")
        yield int(opened), version, float(elapsed) * 1000


def report(label, values):
    p95 = sorted(values)[math.ceil(len(values) * 0.95) - 1]
    print(f"{label:<19} n={len(values):3}  median={statistics.median(values):7.2f} ms  p95={p95:7.2f} ms")


samples = [paths[i % len(paths)] for i in range(args.samples)]
cold = [next(measure([case])) for case in samples]
warm = list(measure([paths[0], *samples]))[1:]
if any(opened for opened, _, _ in warm):
    raise SystemExit("Connection closed during the reuse test. Repeat the measurement.")
print(args.origin, "HTTP", ", ".join(sorted({v for _, v, _ in cold + warm})))
report("Fresh connection", [ms for _, _, ms in cold])
report("Reused connection", [ms for _, _, ms in warm])
