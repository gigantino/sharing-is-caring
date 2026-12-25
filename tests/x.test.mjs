import assert from 'node:assert/strict'
import { test } from 'node:test'
import { fixture, site, sleep, stalled } from './site.mjs'

const openai = '2133960979360985268', thso = '2134009075126161575'

const post = (name, wait = 0) => async () => {
  await sleep(wait)
  return Response.json({ result: { body: fixture('x/' + name + '.json').toString() } }, { headers: { 'cf-browser-session-id': 's' } })
}

function pages(url) {
  const name = decodeURIComponent(url).includes(thso) ? 'thso' : 'openai'
  if (url.host === 'publish.x.com') return new Response(fixture('x/' + name + '.oembed.json'))
  const target = url.pathname === '/yxeFEKZcGW' ? 'https://openai.com/' : 'https://twitter.com/OpenAI/status/' + openai
  if (url.host === 't.co') return new Response(null, { status: 301, headers: { Location: target } })
  return new Response(fixture('x/' + name + '.html'))
}

test('crawlers of one post share one browser and its answer', async t => {
  const { read, calls } = await site(t, { browser: post('openai'), web: pages })
  const [first, second] = await Promise.all([read('/x/' + openai), read('/x/' + openai)])
  assert.equal(first.status, 200)
  assert.deepEqual(first.body, second.body)
  assert.match(first.body.toString(), /og:video" content="https:\/\/video\.twimg\.com/)
  await read('/x/' + openai)
  assert.deepEqual(calls.filter(call => !call.startsWith('pbs.')), ['chromium', 'close', 'x.com/OpenAI/status/' + openai, 't.co/yxeFEKZcGW'])
})

test('without a browser the post comes from public pages and is completed right after', async t => {
  let asked = 0
  const { read, calls } = await site(t, { web: pages, browser: () => ++asked <= 2 ? new Response(null, { status: 429 }) : post('thso')() })
  const { body } = await read('/x/' + thso)
  assert.match(body.toString(), /@thsottiaux/)
  assert.doesNotMatch(body.toString(), / likes/)
  await sleep(900)
  calls.length = 0
  const whole = await read('/x/' + thso)
  assert.match(whole.body.toString(), / likes/)
  assert.deepEqual(calls.filter(call => !call.startsWith('pbs.')), [])
})

test('an update of the X object does not lose the post', async t => {
  const once = source => source.replace('async fetch(request) {', "$& if (!globalThis.updated) { globalThis.updated = true; throw Error('updated') }")
  const { read } = await site(t, { browser: post('thso'), patch: { 'post.js': once } })
  assert.equal((await read('/x/' + thso)).status, 200)
})

test('a Worker without the X object reads the public pages', async t => {
  const { read } = await site(t, { web: pages, patch: { 'index.js': source => source.replace('env.POSTS', 'env.MISSING') } })
  const { status, body } = await read('/x/' + thso)
  assert.equal(status, 200)
  assert.match(body.toString(), /@thsottiaux/)
})

test('an expired post is served at once everywhere', async t => {
  let wait = 0
  const { read, calls, later, forget } = await site(t, { browser: () => post('thso', wait)() })
  const { body } = await read('/x/' + thso)
  wait = 900
  await later(301)
  await forget()
  const again = await read('/x/' + thso)
  assert.deepEqual(again.body, body)
  assert.ok(again.ms < 400, again.ms + ' ms')
  await sleep(1200)
  assert.equal(calls.filter(call => call === 'chromium').length, 2)
})

test('a visitor never waits for X', async t => {
  const { read, calls } = await site(t)
  assert.equal((await read('/x/' + thso, {})).headers.get('location'), 'https://x.com/i/status/' + thso)
  assert.deepEqual(calls, [])
})

test('a second browser helps when the first is slow or fails', async t => {
  const { read, calls } = await site(t, { browser: ({ engine }) => engine === 'kitesurf' ? post('openai')() : post('openai', 3500)() })
  const { status, ms } = await read('/x/' + openai)
  assert.equal(status, 200)
  assert.ok(ms > 1200 && ms < 3400, ms + ' ms')
  assert.equal(calls.filter(call => call === 'kitesurf').length, 1)
  const broken = await site(t, { browser: ({ engine }) => engine === 'kitesurf' ? post('openai')() : Response.json({ result: { body: '{}' } }) })
  const found = await broken.read('/x/' + openai)
  assert.equal(found.status, 200)
  assert.ok(found.ms < ms, found.ms + ' ms is not faster than ' + ms)
})

test('public pages answer when no browser does', async t => {
  const { read } = await site(t, { browser: post('thso', 9000), web: pages })
  const { body, ms } = await read('/x/' + thso)
  assert.match(body.toString(), /@thsottiaux/)
  assert.ok(ms < 6500, ms + ' ms')
})

test('a stalled side page does not hold up the browser', async t => {
  await Promise.all(['publish.x.com', 'x.com'].map(async host => {
    const { read } = await site(t, { browser: post('thso', 1900), web: url => url.host === host ? stalled() : pages(url) })
    const { status, ms } = await read('/x/' + thso)
    assert.equal(status, 200)
    assert.ok(ms < 3800, host + ' ' + ms + ' ms')
  }))
})

test('when everything stalls the crawler gets the link in time', async t => {
  const { read } = await site(t, { browser: post('thso', 9000), web: () => stalled() })
  const { status, ms } = await read('/x/' + thso)
  assert.equal(status, 307)
  assert.ok(ms < 9000, ms + ' ms')
})

test('a post that X denies is shown as far as its public page goes, and remembered', async t => {
  for (const [web, expected] of [[pages, 200], [() => new Response(null, { status: 404 }), 307]]) {
    const { read, calls } = await site(t, { browser: () => Response.json({ result: { status: 404 } }), web })
    assert.equal((await read('/x/' + openai)).status, expected)
    await sleep(100)
    const asked = calls.splice(0)
    assert.equal(asked.filter(call => call === 'chromium').length, 1)
    assert.equal((await read('/x/' + openai)).status, expected)
    assert.deepEqual(calls, [])
  }
})

const failures = {
  'fails': source => source.replace('async refresh(id) {', "$& throw Error('failed')"),
  'has another layout': source => source.replace('Response((saved', "Response('{}' + (saved"),
  'never answers': source => source.replace('async refresh(id) {', '$& await new Promise(() => {})')
}
for (const [name, change] of Object.entries(failures)) {
  test('the site reads the public page itself when the X object ' + name, async t => {
    const { read } = await site(t, { browser: () => new Response(null, { status: 503 }), web: pages, patch: { 'post.js': change } })
    const { status, body, ms } = await read('/x/' + thso)
    assert.equal(status, 200)
    assert.match(body.toString(), /@thsottiaux/)
    assert.ok(ms < 9000, ms + ' ms')
  })
}
