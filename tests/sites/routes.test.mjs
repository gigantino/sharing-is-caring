import assert from 'node:assert/strict'
import { test } from 'node:test'
import { cases } from '../cases.mjs'
import { site } from '../site.mjs'

const large = 'x'.repeat(4097)

cases('Routes', {
  'an unsupported link is refused without asking anyone': {
    'click /example.org/a': 404,
    'discord /example.org/a': 404,
    'link https://example.org/a': 400,
    'preview https://example.org/a': 400,
    [`link ${large}`]: 413,
    [`preview ${large}`]: 413,
    'click /link': 405,
    'click /preview': 405
  },
  'only addresses we hand out draw a card': Object.fromEntries([
    'discord/discord/gh/o/r.png', 'x/20.png', 'gh/o/r/b/dev/a.js.png?L2-L1', 'https://github.com/o/r.png',
    'gh/o/r.png?unused',
    'gh/o/r.png?r=invalid', 'gh/o/r/b/dev/a.js', 'gh/o/r/blob/dev/a.js.png', 'xx/gh/o/r.png', 'sv/hf/org/data.png',
    'hf/org/data/tree/main.png'
  ].map(path => ['image /card/v5/' + path, 404]))
})

test('a link shared from another app opens the builder, also without the service worker', async t => {
  const { read, calls } = await site(t)
  const link = 'HTTPS://soundcloud.com/excision/robokitty#t=1:23'
  for (const [body, wanted] of [[new URLSearchParams({ text: 'Robo Kitty\n' + link }), link],
    ['text=' + 'x'.repeat(16384), '']]) {
    const { status, headers } = await read('/receive', {}, { method: 'POST', body })
    const { pathname, search, hash } = new URL(headers.get('location'), 'https://sharing.sh')
    assert.deepEqual([status, pathname + search], [303, '/'])
    assert.equal(new URLSearchParams(hash.slice(1)).get('share'), wanted)
  }
  assert.deepEqual(calls, [])
})
