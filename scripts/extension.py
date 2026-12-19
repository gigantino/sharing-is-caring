from pathlib import Path
from zipfile import ZipFile, ZipInfo, ZIP_DEFLATED

assets = Path('assets')
files = [*sorted(Path('extension').glob('*')), assets / 'icon.png',
         assets / 'pkg/links.js', assets / 'pkg/links_bg.wasm', Path('LICENSE')]
with ZipFile(assets / 'right-click.zip', 'w') as archive:
    for source in files:
        archive.writestr(ZipInfo(source.name), source.read_bytes(), compress_type=ZIP_DEFLATED)
