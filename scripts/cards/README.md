# Preview artwork

The server draws each PNG with the files in [art](../../src/render/art) and [fonts](../../src/render/fonts). Normal builds use the checked-in assets.

To change an asset, run its command from the repo root.

| Command | Rebuilds |
| --- | --- |
| `node scripts/cards/build.mjs` | The SVG illustrations in this directory |
| `node scripts/cards/huggingface.mjs` | The [Hugging Face logo](https://huggingface.co/brand) from the [official brand assets](https://huggingface.co/datasets/huggingface/brand-assets) |
| `node scripts/cards/languages.mjs` | Language marks for file and diff previews |
| `uv run scripts/card-fonts.py` | Inter, JetBrains Mono and GitHub’s Octicons |

The Node scripts need librsvg and ImageMagick. The Hugging Face and language scripts use curl and verify source hashes before rendering. The language script also needs npm and tar.

Language marks come from [Devicon](https://github.com/devicons/devicon) ([MIT](../../src/render/art/Devicon-MIT.txt)) and [Blood’s site icon](https://blood-lang.org/favicon.svg). The marks identify the languages and belong to their respective owners. Some use a light variant for contrast. Keep the language names in the script consistent with GitHub’s names and the file types in [code.rs](../../src/render/github/code.rs).
