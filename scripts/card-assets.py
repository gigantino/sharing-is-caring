# /// script
# requires-python = ">=3.12"
# dependencies = ["fonttools==4.69.1"]
# ///
"""uv run scripts/card-assets.py rebuilds cards/assets from the fonts, icons and drawings that the cards show."""
import re
import tarfile
import urllib.request
from hashlib import sha256
from io import BytesIO
from pathlib import Path

from fontTools.pens.basePen import BasePen
from fontTools.pens.transformPen import TransformPen
from fontTools.subset import parse_unicodes
from fontTools.ttLib import TTFont

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "cards/assets"
FONTS = "https://raw.githubusercontent.com/google/fonts/214da10a99e5a6d390cb7465c4bd217f4d3f41ce/ofl"
OCTICONS = "https://registry.npmjs.org/@primer/octicons/-/octicons-19.43.0.tgz"
DEVICON = "https://registry.npmjs.org/devicon/-/devicon-2.18.0.tgz"
BLOOD = "https://blood-lang.org/favicon.svg"
HUGGING_FACE = "https://huggingface.co/datasets/huggingface/brand-assets/resolve/main/hf-logo.svg"
HASHES = {
    DEVICON: "23b5d0751ccb12bb25ee94911f36c4c8d876f3096b47487a153c5628d49db534",
    BLOOD: "a05a842b6a0c830278b7b22ce3ddc8b0e8585d7e8087268d254b8beeb7cbfb15",
    HUGGING_FACE: "942cad1ccda905ac5a659dfd2d78b344fccfb84a8a3ac3721e08f488205638a0",
}
CHARACTERS = parse_unicodes(
    "0020-007E,00A0-017F,0370-03FF,0400-045F,2010-2027,2030-203A,20AC,2190-2199,2212,2260,2264,2265"
)
ICONS = {
    "Github": "mark-github", "Branch": "git-branch", "CodeFile": "file-code", "Merge": "git-merge",
    "Pull": "git-pull-request", "Issue": "issue-opened", "Completed": "issue-closed", "Commit": "git-commit",
    "Compare": "git-compare", "Comment": "comment", "Star": "star", "Fork": "repo-forked", "Repo": "repo",
    "Tag": "tag", "Person": "person", "Folder": "file-directory-fill", "File": "file", "Diff": "diff",
    "Discussion": "comment-discussion", "Code": "code", "People": "people", "ArrowLeft": "arrow-left",
    "Approved": "check-circle", "Closed": "git-pull-request-closed", "Draft": "git-pull-request-draft",
}
MARKS = {
    "Rust": "rust", "TypeScript": "typescript", "JavaScript": "javascript", "Python": "python",
    "Go": "go-original-wordmark", "Java": "java", "C#": "csharp", "C": "c", "C++": "cplusplus", "Ruby": "ruby",
    "Elixir": "elixir", "PHP": "php", "Swift": "swift", "Kotlin": "kotlin", "Lua": "lua", "Zig": "zig",
    "Shell": "bash-plain", "JSON": "json", "TOML": "toml", "YAML": "yaml", "HTML": "html5", "CSS": "css3",
    "Markdown": "markdown", "XML": "xml", "Dockerfile": "docker", "Objective-C": "objectivec-plain", "Dart": "dart",
    "Vue": "vuejs", "Svelte": "svelte", "Scala": "scala", "F#": "fsharp", "Haskell": "haskell",
    "Jupyter Notebook": "jupyter", "Nix": "nixos", "R": "r", "Perl": "perl", "PowerShell": "powershell",
    "CoffeeScript": "coffeescript", "CMake": "cmake", "WebAssembly": "wasm", "GraphQL": "graphql-plain",
    "Julia": "julia", "SCSS": "sass", "OCaml": "ocaml", "Astro": "astro", "Clojure": "clojure", "GDScript": "godot",
}


def download(url):
    request = urllib.request.Request(url, headers={"User-Agent": "card-assets"})
    with urllib.request.urlopen(request, timeout=30) as response:
        data = response.read()
    if url in HASHES and sha256(data).hexdigest() != HASHES[url]:
        raise SystemExit(f"Review the changed artwork at {url}")
    return data


def package(url):
    return tarfile.open(fileobj=BytesIO(download(url)))


def save(name, *definitions):
    (OUT / f"{name}.blood").write_text("\n\n".join(["namespace cards", *definitions]) + "\n")


def table(name, kind, rows):
    return f"pub const {name}: [{kind}; {len(rows)}] = [{', '.join(rows)}]"


def drawing(svg):
    text = re.sub(r"<\?.*?\?>|<title>.*?</title>| style=\"line-height[^\"]*\"", "", svg.decode())
    text = re.sub(r"\s+", " ", re.sub(r">\s+<", "><", text)).strip()
    return f'r##"{text}"##'


class OutlinePen(BasePen):
    """Writes an outline as bytes: a step (move, line, curve, close, end), then how far each of its points lies from the last."""

    def __init__(self, shapes):
        super().__init__(shapes)
        self.bytes, self.at, self.start = bytearray(), (0, 0), (0, 0)

    def step(self, kind, *points):
        self.bytes.append(kind)
        for point in points:
            here = tuple(round(value) for value in point)
            for change in (here[0] - self.at[0], here[1] - self.at[1]):
                rest = change * 2 if change >= 0 else -change * 2 - 1
                while rest > 127:
                    self.bytes.append(rest & 127 | 128)
                    rest >>= 7
                self.bytes.append(rest)
            self.at = here

    def _moveTo(self, point):
        self.step(0, point)
        self.start = self.at

    def _lineTo(self, point):
        self.step(1, point)

    def _qCurveToOne(self, control, point):
        self.step(2, control, point)

    def _closePath(self):
        self.step(3)
        self.at = self.start


def glyphs(face, family, axes, outlines):
    source = f"{FONTS}/{family.lower()}"
    (OUT / f"{family}-OFL.txt").write_bytes(download(f"{source}/OFL.txt"))
    font = TTFont(BytesIO(download(f"{source}/{family}%5B{'%2C'.join(axes)}%5D.ttf")))
    shapes, names = font.getGlyphSet(location=axes), font.getBestCmap()
    scale = 1000 / font["head"].unitsPerEm
    for char in sorted(set(CHARACTERS) & set(names)):
        shape, pen = shapes[names[char]], OutlinePen(shapes)
        shape.draw(TransformPen(pen, (scale, 0, 0, -scale, 0, 0)))
        yield f"({face << 16 | char}, {round(shape.width * scale)}, {len(outlines)})"
        outlines += pen.bytes + b"\x04"


def icons():
    with package(OCTICONS) as files:
        (OUT / "Octicons-MIT.txt").write_bytes(files.extractfile("package/LICENSE").read())
        for icon in ICONS.values():
            svg = files.extractfile(f"package/build/svg/{icon}-16.svg").read().decode()
            yield f'"{"".join(re.findall(r" d=\"([^\"]+)\"", svg))}"'


def marks():
    yield "Blood", drawing(re.sub(rb"<rect[^>]+/>", b"", download(BLOOD)).replace(b"0 0 1024 1024", b"152 144 720 720"))
    yield "Hugging Face", drawing(download(HUGGING_FACE))
    with package(DEVICON) as files:
        (OUT / "Devicon-MIT.txt").write_bytes(files.extractfile("package/LICENSE").read())
        for name, icon in MARKS.items():
            variant = icon if "-" in icon else f"{icon}-original"
            svg = files.extractfile(f"package/icons/{icon.split('-')[0]}/{variant}.svg").read()
            svg = re.sub(rb"<svg (?![^>]*fill=)", rb'<svg fill="#f5f5f5" ', svg)
            yield name, drawing(re.sub(rb"(?i)#(000014|0b5a9d|150426|28334c|293138)", b"#f5f5f5", svg))


def art():
    for file in sorted((ROOT / "scripts/cards").glob("*.svg")):
        yield f"pub const {file.stem.upper().replace('-', '_')}: str = {drawing(file.read_bytes())}"


outlines = bytearray()
fonts = [
    *glyphs(0, "Inter", {"opsz": 20, "wght": 595}, outlines), *glyphs(1, "JetBrainsMono", {"wght": 500}, outlines),
    *glyphs(2, "Inter", {"opsz": 20, "wght": 400}, outlines),
]
blob = "".join(f"\\x{byte:02x}" for byte in outlines)
save("fonts", table("GLYPHS", "(u32, u32, u32)", fonts), f'pub const OUTLINES: [u8; {len(outlines)}] = b"{blob}"')
names = f"@derive(Copy, Eq, std.EnumTag)\npub enum Icon {{ {', '.join(ICONS)} }}"
save("icons", names, table("ICONS", "str", [*icons()]))
save("marks", table("MARKS", "(str, str)", [f'("{name}", {svg})' for name, svg in marks()]))
save("art", *art())
