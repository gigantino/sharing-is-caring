import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import { runInNewContext } from 'node:vm'
import { shorten } from '../assets/parser.js'

test('the extension copies one link at a time and prepares its preview', async t => {
  const copied = [], asked = [], badges = []
  let click, open = false
  const chrome = {
    contextMenus: { onClicked: { addListener(listener) { click = listener } } },
    action: { setBadgeText: ({ text }) => badges.push(text), setTitle() {} },
    runtime: { onInstalled: { addListener() {} }, sendMessage: async ({ text }) => copied.push(text) },
    offscreen: { async createDocument() { assert.ok(!open); open = true }, async closeDocument() { assert.ok(open); open = false } }
  }
  const fetch = t.mock.method(globalThis, 'fetch', async (url, { body }) => {
    asked.push(url + ' ' + body)
    return new Response('/sc/a/b')
  })
  const menu = readFileSync(new URL('../extension/menu.js', import.meta.url), 'utf8').replace(/^import .*$/m, '')
  runInNewContext(menu, { chrome, shorten, fetch, setTimeout() {} })
  await Promise.all(['https://x.com/jack/status/20?s=19', 'https://on.soundcloud.com/abc', 'https://example.org/'].map(linkUrl => click({ linkUrl })))
  assert.deepEqual(copied, ['https://sharing.sh/x/jack/20', 'https://sharing.sh/sc/a/b'])
  assert.deepEqual(asked, ['https://sharing.sh/preview /x/jack/20', 'https://sharing.sh/link https://on.soundcloud.com/abc', 'https://sharing.sh/preview /sc/a/b'])
  assert.deepEqual([badges, open], [['✓', '✓', 'N/A'], false])
})
