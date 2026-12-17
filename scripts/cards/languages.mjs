// Pre-rasterise language marks for the indexed PNG canvas. Requires npm,
// librsvg, ImageMagick and tar. No icon downloads or SVG parsing at runtime.
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { deflateRawSync } from 'node:zlib'

const out = new URL('../../src/render/github/art/', import.meta.url)
const marks = {
  Blood: null, Rust: 'rust', TypeScript: 'typescript', JavaScript: 'javascript',
  Python: 'python', Go: 'go-original-wordmark', Java: 'java', 'C#': 'csharp', C: 'c', 'C++': 'cplusplus',
  Ruby: 'ruby', Elixir: 'elixir', PHP: 'php', Swift: 'swift', Kotlin: 'kotlin',
  Lua: 'lua', Zig: 'zig', Shell: 'bash-plain', JSON: 'json', TOML: 'toml', YAML: 'yaml',
  HTML: 'html5', CSS: 'css3', Markdown: 'markdown', XML: 'xml', Dockerfile: 'docker',
  'Objective-C': 'objectivec-plain', Dart: 'dart', Vue: 'vuejs', Svelte: 'svelte',
  Scala: 'scala', 'F#': 'fsharp', Haskell: 'haskell', 'Jupyter Notebook': 'jupyter',
  Nix: 'nixos', R: 'r', Perl: 'perl', PowerShell: 'powershell', CoffeeScript: 'coffeescript',
  CMake: 'cmake', WebAssembly: 'wasm', GraphQL: 'graphql-plain', Julia: 'julia',
  SCSS: 'sass', OCaml: 'ocaml', Astro: 'astro', Clojure: 'clojure', GDScript: 'godot',
}

// Editor and language charts don't use the illustration highlights. Reuse 24
// of them for saturated logo colours, alongside the stable font ramps.
const rgb = n => [n >> 16, n >> 8 & 255, n & 255]
const paper = rgb(0x10121b)
const colors = [
  0x080c10, 0xfffffe, 0xf0db4f, 0xfab32a, 0xf05032, 0xd5223e,
  0xe34376, 0x8c1d32, 0x6a2f99, 0x9762da, 0x5b70ad, 0x3178c6,
  0x1b468b, 0x0255c5, 0x1b9fdf, 0x50c5f8, 0x008995, 0x39b98b,
  0x7cb842, 0xd1d4df, 0xf7863c, 0x888888, 0x2d3946, 0xfbb246
].map(rgb)
const palette = [0xf6f7ff,0xc3cae0,0x929dbb,0xff8292,0xffc781,0x70e2ae,0x72dde4,
  0x87baff,0xc1a2ff,0xf69cd7].flatMap(color => Array.from({length:16}, (_, t) =>
    rgb(color).map((v, k) => Math.round((paper[k] * (15 - t) + v * t) / 15))))
colors.forEach((v, i) => { palette[224 + i] = v })
const cache = new Map()
function index(r, g, b) {
  const key = r << 16 | g << 8 | b
  if (cache.has(key)) return cache.get(key)
  let best = Infinity, ix
  palette.forEach(([a, c, d], i) => {
    const score = (a-r)**2 + (c-g)**2 + (d-b)**2
    if (score < best) { best = score; ix = i }
  })
  cache.set(key, ix)
  return ix
}

function render(name, svg, side) {
  const size = side + 'x' + side
  const png = execFileSync('rsvg-convert', ['-w', '384', '-h', '384', '-a'], { input: svg })
  const mono = ['Rust', 'Markdown', 'CoffeeScript', 'Shell', 'Objective-C'].includes(name)
  const raw = execFileSync('magick', ['-', '-trim', '+repage', '-filter', 'Lanczos',
    '-resize', size, '-gravity', 'center', '-background', 'none', '-extent', size,
    '-depth', '8', 'rgba:-'], { input: png })
  if (raw.length !== side * side * 4) throw Error(name)
  const pixels = Buffer.alloc(side * side)
  const darkType = ['Astro', 'TOML', 'YAML'].includes(name)
  for (let i = 0; i < pixels.length; ++i) {
    const a = raw[i * 4 + 3] / 255
    const light = mono || (darkType && raw[i * 4] < 60)
    const channel = k => Math.round((light ? 245 : raw[i * 4 + k]) * a + paper[k] * (1 - a))
    pixels[i] = index(channel(0), channel(1), channel(2))
  }
  return deflateRawSync(pixels, { level: 9 })
}

function checked(bytes, hash) {
  if (createHash('sha256').update(bytes).digest('hex') !== hash) throw Error('Unexpected artwork')
  return bytes
}

const temp = mkdtempSync(join(tmpdir(), 'language-marks-'))
try {
  const archive = execFileSync('npm', ['pack','--silent','--ignore-scripts','devicon@2.18.0'], { cwd:temp }).toString().trim()
  checked(readFileSync(join(temp, archive)), '23b5d0751ccb12bb25ee94911f36c4c8d876f3096b47487a153c5628d49db534')
  const files = Object.values(marks).filter(Boolean).map(icon =>
    'package/icons/' + icon.split('-')[0] + '/' + icon + (icon.includes('-') ? '' : '-original') + '.svg')
  execFileSync('tar', ['xzf', archive, 'package/LICENSE', ...files], { cwd: temp })
  const blood = checked(execFileSync('curl', ['-fsS','https://blood-lang.org/favicon.svg']),
    'a05a842b6a0c830278b7b22ce3ddc8b0e8585d7e8087268d254b8beeb7cbfb15')
  const names = Object.keys(marks)
  const tiles = names.flatMap((name, i) => {
    const svg = i ? readFileSync(join(temp, files[i - 1])) : blood.toString().replace(/<rect[^>]+\/>/, '')
    return [render(name, svg, 42), render(name, svg, 96)]
  })
  // Palette, little-endian tile offsets, then independent deflate streams.
  // A file card inflates 1,764 bytes, regardless of how many marks we ship.
  const palette = Buffer.from(colors.flat())
  const offsets = Buffer.alloc((tiles.length + 1) * 4)
  let pos = palette.length + offsets.length
  offsets.writeUInt32LE(pos)
  tiles.forEach((tile, i) => {
    pos += tile.length
    offsets.writeUInt32LE(pos, (i + 1) * 4)
  })
  writeFileSync(new URL('languages.bin', out), Buffer.concat([palette, offsets, ...tiles]))
  writeFileSync(new URL('languages.txt', out), names.join('\n') + '\n')
  writeFileSync(new URL('Devicon-MIT.txt', out), readFileSync(join(temp, 'package/LICENSE')))
} finally {
  rmSync(temp, { recursive:true, force:true })
}
