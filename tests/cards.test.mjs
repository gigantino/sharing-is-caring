import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { test } from 'node:test'
import { brotliDecompressSync, inflateSync } from 'node:zlib'
import { fixture, site } from './site.mjs'

const most = 0.75
const golden = name => new URL('fixtures/cards/' + name + '.png', import.meta.url)
const pixels = png => Buffer.concat([png.subarray(0, 33), inflateSync(png.subarray(41, 41 + png.readUInt32BE(33)))])

test('every kind of card looks like its saved image and draws within the stack', async t => {
  const dir = mkdtempSync(join(tmpdir(), 'cards-'))
  t.after(() => rmSync(dir, { recursive: true }))
  const text = brotliDecompressSync(fixture('cards.jsonl.br')).toString()
  writeFileSync(join(dir, 'cards.jsonl'), text)
  const pack = new URL('../build/pack', import.meta.url).pathname
  const packed = execFileSync(pack, [join(dir, 'cards.jsonl')], { maxBuffer: 1 << 26 }).toString().split('\n')
  const { read, kept, keep, memory } = await site(t, {
    web: ({ host, pathname }) => host === 'avatars.githubusercontent.com'
      ? new Response(fixture('avatars/' + pathname.split('/').pop()))
      : new Response(null, { status: 503 })
  })
  for (const [i, line] of text.trim().split('\n').entries()) {
    const { name, path } = JSON.parse(line)
    const url = 'https://card' + i + '.invalid' + path
    await read(url)
    const [shelf, key] = (await kept()).at(-1)
    await keep(shelf, key, Buffer.from(packed[i], 'base64'))
    await memory()
    const { status, body, ms } = await read(url)
    const [{ stack, used, memory: size }] = await memory()
    t.diagnostic([name, ms + ' ms', body.length + ' bytes', used + ' of ' + stack + ' stack', size + ' memory'].join(', '))
    assert.equal(status, 200, name + ' ' + body)
    assert.ok(used <= most * stack, name)
    if (process.env.UPDATE) writeFileSync(golden(name), body)
    else assert.ok(pixels(body).equals(pixels(readFileSync(golden(name)))), name + ' changed. Run it with UPDATE=1 and look at the images')
  }
})
