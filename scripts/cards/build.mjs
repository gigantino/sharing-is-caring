// Run with Node, librsvg and ImageMagick when an illustration changes.
// Store final palette indices so the Worker never has to parse SVG or PNG.
import { execFileSync } from 'node:child_process'
import { readdirSync, writeFileSync } from 'node:fs'
import { deflateRawSync } from 'node:zlib'

const here = new URL('./', import.meta.url)
const out = new URL('../../src/render/art/', here)

// Match the dark, accent and highlight ramps in canvas.rs.
function index(value) {
  if (!value) return 0
  if (value < 64) return 192 + Math.floor(value / 2)
  if (value < 224) return 224 + Math.floor((value - 64) * 24 / 160)
  return 248 + Math.floor((value - 224) / 4)
}

for (const name of readdirSync(here).filter(name => name.endsWith('.svg'))) {
  const input = execFileSync('rsvg-convert', ['--width', '1080', '--background-color', 'black', name], { cwd: here })
  const mask = execFileSync('magick', [
    '-', '-trim', '+repage', '-resize', '720x624>', '-gravity', 'center',
    '-background', 'black', '-extent', '720x624', '-filter', 'Triangle',
    '-resize', '240x208', '-colorspace', 'Gray', '-depth', '8', 'gray:-'
  ], { input })
  if (mask.length !== 240 * 208) throw new Error('Unexpected image dimensions for ' + name)
  const target = new URL(name.replace('.svg', '.deflate'), out)
  writeFileSync(target, deflateRawSync(mask.map(index), { level: 9 }))
}
