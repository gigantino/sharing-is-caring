const assert = require('node:assert/strict')
const { readFileSync } = require('node:fs')
const { test } = require('node:test')

test('copy and the Discord viewer reuse one preview without sending the original URL', async t => {
  const { preview } = await import('../assets/preview.js')
  const component = { type: 17, components: [{ type: 10, content: 'Hi' }] }
  const path = '/sv/x/jack/20'
  const fetch = t.mock.method(globalThis, 'fetch', async () => Response.json({ component }))
  const first = preview(path)
  assert.equal(preview(path), first)
  assert.deepEqual(await first, { component })
  assert.deepEqual(await preview(path), { component })
  assert.equal(fetch.mock.callCount(), 1)
  const [url, options] = fetch.mock.calls[0].arguments
  assert.equal(url, '/preview')
  assert.equal(options.body, path)
  assert.equal(options.method, 'POST')
  assert.equal(options.credentials, 'omit')
  assert.equal(options.keepalive, true)
  await preview('/x/jack/20')
  assert.equal(fetch.mock.callCount(), 2)
})

test('one preview supplies both the SoundCloud card and its Discord message', async t => {
  const { preview } = await import('../assets/preview.js')
  const result = {
    component: { type: 17, components: [{ type: 10, content: 'Flickermood' }] },
    discord_message: '**Forss** · 3:33\nhttps://soundcloud.com/forss/flickermood'
  }
  const fetch = t.mock.method(globalThis, 'fetch', async () => Response.json(result))
  const path = '/sc/forss/flickermood'
  assert.deepEqual(await preview(path), result)
  assert.equal((await preview(path)).discord_message, result.discord_message)
  assert.equal(fetch.mock.callCount(), 1)
})

test('temporary errors leave the next preview free to retry', async t => {
  const { preview } = await import('../assets/preview.js')
  const fetch = t.mock.method(globalThis, 'fetch', async () => new Response(null, { status: 503 }))
  fetch.mock.mockImplementationOnce(async () => { throw new Error('Offline') })
  for (let i = 0; i < 3; i++) assert.equal(await preview('/x/21'), undefined)
  assert.equal(fetch.mock.callCount(), 3)
})

test('installed app receives shared URLs in a local fragment and leaves other requests alone', async t => {
  const manifest = JSON.parse(readFileSync('assets/app.webmanifest', 'utf8'))
  const { action, method, params } = manifest.share_target
  const origin = 'https://sharing.sh'
  let onFetch
  globalThis.self = {
    location: new URL(origin),
    addEventListener(type, handler) {
      if (type === 'fetch') onFetch = handler
    }
  }
  t.after(() => { delete globalThis.self })
  await import('../assets/receive.js')
  function open(data, overrides) {
    const request = { url: origin + action, mode: 'navigate', method, formData: async () => new URLSearchParams(data), ...overrides }
    let response
    onFetch({ request, respondWith(promise) { response = promise } })
    return response
  }
  const url = 'https://soundcloud.com/excision/robokitty?x=1&y=a+b#t=1:23'
  for (const data of [{ [params.url]: url }, { [params.text]: 'Robo Kitty\n' + url }, { [params.title]: url }]) {
    const response = await open(data)
    assert.equal(response.status, 303)
    assert.equal(response.headers.get('Location'), origin + '/#share=' + encodeURIComponent(url))
  }
  assert.equal((await open({ text: 'Just text' })).headers.get('Location'), origin + '/#share=')
  assert.equal(open({}, { method: 'GET' }), undefined)
  assert.equal(open({}, { mode: 'cors' }), undefined)
  assert.equal(open({}, { url: 'https://example.org' + action }), undefined)
  assert.equal(open({}, { url: origin + '/preview' }), undefined)
})

test('overlapping extension clicks copy and warm only the latest link', async () => {
  const started = Promise.withResolvers()
  const ready = Promise.withResolvers()
  const copied = [], warmed = [], badges = []
  let click, open = false
  const chrome = {
    contextMenus: { onClicked: { addListener(fn) { click = fn } } },
    action: { setBadgeText({ text }) { badges.push(text) }, setTitle() {} },
    runtime: {
      onInstalled: { addListener() {} },
      async sendMessage({ text }) { copied.push(text); return true }
    },
    offscreen: {
      async hasDocument() { return open },
      async createDocument() { started.resolve(); await ready.promise; open = true },
      async closeDocument() { assert.ok(open); open = false }
    }
  }
  const menu = readFileSync('extension/menu.js', 'utf8').replace(/^import .*$/m, '')
  require('node:vm').runInNewContext(menu, {
    chrome, navigator: {}, init: async () => {}, shorten: url => new URL(url).pathname,
    fetch: async (_, { body }) => warmed.push(body), setTimeout() {}, clearTimeout() {}
  })
  const first = click({ linkUrl: 'https://example.com/1' })
  await started.promise
  const second = click({ linkUrl: 'https://example.com/2' })
  await new Promise(resolve => setImmediate(resolve))
  ready.resolve()
  await Promise.all([first, second])
  assert.deepEqual(copied, ['https://sharing.sh/2'])
  assert.deepEqual(warmed, ['/2'])
  assert.deepEqual(badges, ['✓'])
  assert.equal(open, false)
})

test('paper previews preserve bracketed titles and keep complete records and source links', async t => {
  const { previewCard, researchRecord } = await import('../assets/preview.js')
  const original = globalThis.document
  t.after(() => {
    if (original === undefined) delete globalThis.document
    else globalThis.document = original
  })
  globalThis.document = {
    createElement(tag) {
      return {
        tag, style: {}, children: [],
        setAttribute(name, value) { this[name] = value },
        append(...nodes) { this.children.push(...nodes) }
      }
    }
  }
  const title = 'Observations [part 1] & A_B'
  const source = 'https://arxiv.org/abs/1706.03762'
  const card = previewCard({ accent_color: 1, components: [
    { type: 10, content: '## Observations \\[part 1\\] & A\\_B\n-# [arXiv](' + source + ')' }
  ] })
  assert.equal(card.children[0].children[0].children.join(''), title)
  const link = card.children[0].children[1].children.find(el => el.tag === 'a')
  assert.equal(link.textContent, 'arXiv')
  assert.equal(link.href, source)
  const authors = Array.from({ length: 77 }, (_, i) => 'Author ' + (i + 1))
  const abstract = 'Long paper. '.repeat(600)
  const record = researchRecord({ title, source, kind: 'PubMed', publication_type: 'Retracted Publication', authors, abstract, citation: 'Source.', topics: [], facts: [], resources: [['PDF', source.replace('/abs/', '/pdf/')]] })
  assert.match(record.children.find(e => e.tag === 'small').textContent, /Retracted Publication/)
  assert.equal(record.children.find(e => e.tag === 'details').children[1], authors.join(', '))
  assert.equal(record.children.find(e => e.className === 'abstract').textContent, abstract)
  assert.equal(record.children.find(e => e.tag === 'nav').children.length, 2)
})
