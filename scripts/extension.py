from pathlib import Path
from zipfile import ZipFile, ZipInfo, ZIP_DEFLATED

assets = Path('assets')
files = [*sorted(Path('extension').iterdir()), assets / 'icon.png',
         assets / 'parser.js', assets / 'parser.wasm.js', Path('LICENSE')]
with ZipFile(assets / 'right-click.zip', 'w') as archive:
    for source in files:
        archive.writestr(ZipInfo(source.name), source.read_bytes(), compress_type=ZIP_DEFLATED)
