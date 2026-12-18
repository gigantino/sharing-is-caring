// One 52px mark, precomposited on the card's solid background.
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { writeFileSync } from 'node:fs'
import { deflateRawSync } from 'node:zlib'

const source = 'https://huggingface.co/datasets/huggingface/brand-assets/resolve/main/hf-logo.svg'
const svg = execFileSync('curl', ['-fsSL', source])
const hash = createHash('sha256').update(svg).digest('hex')
if (hash !== '942cad1ccda905ac5a659dfd2d78b344fccfb84a8a3ac3721e08f488205638a0') {
  throw new Error('Review the updated Hugging Face mark')
}
const input = execFileSync('rsvg-convert', ['--width', '208', '--background-color', '#10121b'], {input: svg})
const rgb = execFileSync('magick', ['-', '-resize', '52x52', '+dither', '-colors', '16', '-depth', '8', 'rgb:-'], {input})
const palette = Buffer.alloc(16 * 3)
const pixels = Buffer.alloc(52 * 52)
const colors = new Map()
for (let i = 0; i < pixels.length; i++) {
  const color = rgb.readUIntBE(i * 3, 3)
  if (!colors.has(color)) {
    palette.writeUIntBE(color, colors.size * 3, 3)
    colors.set(color, colors.size)
  }
  // The card doesn't use red text, so its 16 palette entries are free.
  pixels[i] = 48 + colors.get(color)
}
const out = new URL('../../src/render/art/huggingface.bin', import.meta.url)
writeFileSync(out, Buffer.concat([palette, deflateRawSync(pixels, { level: 9 })]))
