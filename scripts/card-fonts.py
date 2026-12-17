# /// script
# requires-python = ">=3.11"
# dependencies = ["fonttools==4.69.1"]
# ///
"""uv run scripts/card-fonts.py rebuilds the embedded, unhinted font subsets."""
from io import BytesIO
from pathlib import Path
import tarfile
import urllib.request
from xml.etree import ElementTree

from fontTools import subset
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.cu2quPen import Cu2QuPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.svgLib.path import parse_path
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

OUT = Path(__file__).resolve().parents[1] / "src/render/github/fonts"
FONTS = "https://raw.githubusercontent.com/google/fonts/214da10a99e5a6d390cb7465c4bd217f4d3f41ce/ofl"
OCTICONS = "https://registry.npmjs.org/@primer/octicons/-/octicons-19.43.0.tgz"


def download(url):
    with urllib.request.urlopen(url, timeout=30) as response:
        return response.read()


def font(name, axes):
    base = f"{FONTS}/{name.lower()}"
    license = download(f"{base}/OFL.txt")
    file = f"{name}%5B{'%2C'.join(axes)}%5D.ttf"
    face = TTFont(BytesIO(download(f"{base}/{file}")), recalcTimestamp=False)
    instantiateVariableFont(face, axes, inplace=True)
    opts = subset.Options()
    opts.hinting = False
    opts.layout_features = []
    opts.drop_tables += ["GPOS", "GDEF", "GSUB", "STAT"]
    chars = subset.Subsetter(options=opts)
    chars.populate(unicodes=subset.parse_unicodes(
        "0020-007E,00A0-017F,0370-03FF,0400-045F,2010-2027,2030-203A,20AC,2190-2199,2212,2260,2264,2265"
    ))
    chars.subset(face)
    face["name"].setName(license.decode(), 13, 3, 1, 0x409)
    face.save(OUT / f"{name}.ttf")
    (OUT / f"{name}-OFL.txt").write_bytes(b"\n".join(line.rstrip() for line in license.split(b"\n")))


def icons():
    # Keep these in the same order as Icon in canvas.rs.
    names = """mark-github git-branch file-code git-merge git-pull-request
    issue-opened issue-closed git-commit git-compare comment star repo-forked
    repo tag person file-directory-fill file diff comment-discussion code
    people arrow-left check-circle git-pull-request-closed git-pull-request-draft law eye""".split()
    glyphs = {".notdef": TTGlyphPen(None).glyph()}
    with tarfile.open(fileobj=BytesIO(download(OCTICONS))) as archive:
        license = archive.extractfile("package/LICENSE").read()
        for name in names:
            svg = ElementTree.parse(archive.extractfile(f"package/build/svg/{name}-16.svg"))
            pen = TTGlyphPen(None)
            curves = Cu2QuPen(pen, 1)
            for path in svg.iter("{http://www.w3.org/2000/svg}path"):
                parse_path(path.attrib["d"], TransformPen(curves, (64, 0, 0, -64, 0, 1024)))
            glyphs[name] = pen.glyph()
    face = FontBuilder(1024, isTTF=True)
    face.setupGlyphOrder(list(glyphs))
    face.setupCharacterMap({0xE000 + i: name for i, name in enumerate(names)})
    face.setupGlyf(glyphs)
    face.setupHorizontalMetrics({name: (1024, getattr(g, "xMin", 0)) for name, g in glyphs.items()})
    face.setupHorizontalHeader(ascent=1024, descent=0)
    face.setupOS2(sTypoAscender=1024, sTypoDescender=0, usWinAscent=1024, usWinDescent=0)
    face.setupNameTable({"familyName": "Octicons", "styleName": "Regular", "licenseDescription": license.decode()})
    face.setupPost(keepGlyphNames=False)
    face.font["head"].created = face.font["head"].modified = 3800000000
    face.save(OUT / "Octicons.ttf")
    (OUT / "Octicons-MIT.txt").write_bytes(license)


OUT.mkdir(parents=True, exist_ok=True)
font("Inter", {"opsz": 20, "wght": 595})
font("JetBrainsMono", {"wght": 500})
icons()
