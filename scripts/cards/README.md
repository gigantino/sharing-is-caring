# Card artwork

The server draws its PNG cards from the vector files in [cards/assets](../../cards/assets). Normal builds use the checked-in files. Run this after changing a drawing in this directory, an icon or a font:

```sh
uv run scripts/card-assets.py
```

| File | Source |
| --- | --- |
| `art.blood` | The drawings in this directory. Their grays become the accent color of the card |
| `fonts.blood` | [Inter](https://github.com/google/fonts/tree/main/ofl/inter) and [JetBrains Mono](https://github.com/google/fonts/tree/main/ofl/jetbrainsmono) ([OFL](../../cards/assets/Inter-OFL.txt)) |
| `icons.blood` | [Octicons](https://github.com/primer/octicons) ([MIT](../../cards/assets/Octicons-MIT.txt)) |
| `marks.blood` | [Devicon](https://github.com/devicons/devicon) ([MIT](../../cards/assets/Devicon-MIT.txt)), [Blood’s site icon](https://blood-lang.org/favicon.svg) and the [Hugging Face logo](https://huggingface.co/brand) |

The script stops if a downloaded logo no longer matches its saved hash. The marks identify languages and services and belong to their owners. Some use a light variant for contrast. Keep the language names in the script the same as in [language.blood](../../cards/language.blood).

Afterwards, run `blood test tests`. It leaves every card that changed in `build/cards`. Look at them and copy the good ones to `tests/fixtures/cards`.
