# GitHub preview artwork

The server draws each PNG with the files in [art](../../src/render/github/art) and [fonts](../../src/render/github/fonts). Normal builds use the checked-in assets.

To change an asset, run its command from the repo root.

| Command | Rebuilds |
| --- | --- |
| `node scripts/cards/build.mjs` | The SVG illustrations in this directory |
| `node scripts/cards/languages.mjs` | Small language marks and larger versions for the chart |
| `uv run scripts/card-fonts.py` | Inter, JetBrains Mono and GitHub’s Octicons |

The two Node scripts need librsvg and ImageMagick. The language script also uses npm, tar and curl. It checks the source hashes before rendering.

Language marks come from [Devicon](https://github.com/devicons/devicon) ([MIT](../../src/render/github/art/Devicon-MIT.txt)) and [Blood’s site icon](https://blood-lang.org/favicon.svg). The marks identify the languages and belong to their respective owners. Some use a light variant for contrast. Keep the language names in the script consistent with GitHub’s names and the file types in [code.rs](../../src/render/github/code.rs).
