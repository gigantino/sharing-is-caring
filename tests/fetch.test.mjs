import assert from 'node:assert/strict'
import { generateKeyPairSync, sign } from 'node:crypto'
import { test } from 'node:test'
import { fixture, site, sleep, stalled } from './site.mjs'

const code = 'CmUv48DLvxd'
const page = `<html><head>
<meta property="og:title" content="A post">
<meta property="og:description" content="Text">
<meta property="og:image" content="https://scontent.cdninstagram.com/a.jpg"></head></html>`
const embed = url => url.pathname.endsWith('/embed/captioned/')

test('a repository card draws within the stack', async t => {
  const pages = JSON.parse(fixture('github.json'))
  const { read, memory } = await site(t, { web: ({ host, pathname, search }) =>
    new Response(host === 'avatars.githubusercontent.com' ? fixture('avatars/2') : pages[host + pathname + search] ?? 'Unknown') })
  await read('/x/20', {})
  await memory()
  const { status, headers } = await read('/card/v6/gh/rust-lang/rust.png')
  const [{ stack, used }] = await memory()
  assert.deepEqual([status, headers.get('content-type')], [200, 'image/png'])
  assert.ok(used > 0.4 * stack && used < 0.75 * stack, used + ' of ' + stack)
})

test('an error answer counts as soon as its status is known', async t => {
  for (const first of [() => stalled(429), () => new Response(new Uint8Array(3 << 20), { status: 404 })]) {
    const { read } = await site(t, { web: url => embed(url) ? first() : new Response(page) })
    const { status, ms } = await read('/p/' + code)
    assert.equal(status, 200)
    assert.ok(ms < 3000, ms + ' ms')
  }
})

test('a request that was refused for its shared address takes another way, twice at most', async t => {
  let refusals = 2
  const ways = []
  const { read } = await site(t, { web: (url, request) => {
    if (embed(url)) return new Response('')
    ways.push(request.cf?.cacheEverything ? 'cache layer' : 'direct')
    const spent = { status: 403, headers: { 'X-RateLimit-Remaining': '0' } }
    return refusals-- > 0 ? new Response(null, refusals % 2 ? { status: 429 } : spent) : new Response(page)
  } })
  assert.equal((await read('/p/' + code)).status, 200)
  assert.deepEqual(ways, ['direct', 'cache layer', 'cache layer'])
  refusals = 9
  assert.equal((await read('/p/DmUv48DLvxd')).status, 307)
  assert.equal(ways.length, 6)
})

test('every request says that it accepts any type', async t => {
  const accepted = []
  const { read } = await site(t, { web: (url, request) => {
    accepted.push(request.headers.get('Accept'))
    return embed(url) ? new Response('') : new Response(page)
  } })
  await read('/p/' + code)
  assert.deepEqual(accepted, ['*/*', '*/*'])
})

test('only Discord can send commands', async t => {
  const { publicKey, privateKey } = generateKeyPairSync('ed25519')
  const value = publicKey.export({ format: 'der', type: 'spki' }).subarray(-32).toString('hex')
  const env = { DISCORD_PUBLIC_KEY: { type: 'text', value } }
  const { read, calls } = await site(t, {
    env,
    web: () => new Response(null, { status: 301, headers: { Location: 'https://www.tiktok.com/@a/video/6718335390845095173' } })
  })
  const body = link => JSON.stringify({ type: 2, data: { name: 'share', options: [{ type: 3, name: 'link', value: link }, { type: 3, name: 'note', value: 'Tänk 🩸' }] } })
  const send = (body, headers) => read('/discord', headers, { method: 'POST', body })
  const signed = body => ({ 'X-Signature-Timestamp': '1', 'X-Signature-Ed25519': sign(null, Buffer.from('1' + body), privateKey).toString('hex') })
  const content = async body => JSON.parse((await send(body, signed(body))).body).data.content

  const post = body('https://x.com/jack/status/20?s=19')
  assert.equal(await content(post), 'Tänk 🩸\nhttps://sharing.sh/x/jack/20')
  assert.deepEqual(calls, [])
  assert.equal(await content(body('https://vm.tiktok.com/abc')), 'Tänk 🩸\nhttps://sharing.sh/tt/a/6718335390845095173')
  const good = signed(post)
  for (const headers of [{}, { ...good, 'X-Signature-Timestamp': '2' }, { ...good, 'X-Signature-Ed25519': 'zz' }, signed(post + ' ')]) {
    assert.equal((await send(post, headers)).status, 401)
  }
  const full = await site(t, { env, patch: { 'sandbox.js': source => source.replace('isFull = () =>', 'isFull = () => true ||') } })
  assert.equal((await full.read('/discord', good, { method: 'POST', body: post })).status, 503)
})

test('a stalled page ends at its time limit', async t => {
  const { read } = await site(t, { web: () => stalled() })
  const { status, ms } = await read('/p/' + code)
  assert.equal(status, 307)
  assert.ok(ms > 3500 && ms < 8000, ms + ' ms')
})

test('an entry that cannot be read is fetched again', async t => {
  const { read, calls, kept, cached, keep } = await site(t, { web: url => embed(url) ? new Response('') : new Response(page) })
  await read('/p/' + code)
  await sleep(100)
  const asked = calls.length
  await read('/p/' + code)
  assert.equal(calls.length, asked)
  const [[name, key]] = await kept()
  const { body: saved } = await cached(name, key)
  for (const body of [Buffer.concat([saved, Buffer.alloc(1)]), saved.subarray(0, -1), '{}', '']) {
    await keep(name, key, body)
    calls.length = 0
    assert.equal((await read('/p/' + code)).status, 200)
    assert.equal(calls.length, asked)
    await sleep(50)
  }
})

test('an expired preview is served at once, then refreshed once', async t => {
  const outcomes = [[() => new Response(page.replace('Text', 'Later')), 'Later'], [() => new Response(null, { status: 503 }), 'Text'], [() => new Response(null, { status: 404 }), undefined]]
  await Promise.all(outcomes.map(async ([next, expected]) => {
    let answer = () => new Response(page)
    const { read, calls, later } = await site(t, { web: url => embed(url) ? new Response('') : answer() })
    const text = async () => (await read('/p/' + code)).body.toString().match(/og:description" content="(\w+)/)?.[1]
    assert.equal(await text(), 'Text')
    await later(301)
    answer = () => sleep(500).then(next)
    calls.length = 0
    const start = performance.now()
    assert.deepEqual([await text(), await text()], ['Text', 'Text'])
    assert.ok(performance.now() - start < 400)
    await sleep(800)
    assert.equal(calls.length, 2)
    assert.equal(await text(), expected)
    assert.equal(calls.length, 2)
  }))
})

test('a trap gives the crawler the link and is not remembered', async t => {
  const { read } = await site(t, { patch: { 'sandbox.js': source => source.replace('js_cached: (', "js_cached: () => { throw new WebAssembly.RuntimeError('trap') }, unused: (") } })
  const { status, headers } = await read('/p/' + code)
  assert.equal(status, 307)
  assert.equal(headers.get('cache-control'), 'no-store')
})

test('requests that never finish take no previews from others', async t => {
  const { read } = await site(t, { web: url => embed(url) ? new Response('') : new Response(page) })
  const begin = () => new ReadableStream({ start: controller => controller.enqueue(Buffer.from('https://')) })
  const stuck = Array.from({ length: 80 }, () => read('/link', {}, { method: 'POST', body: begin(), duplex: 'half' }))
  await sleep(500)
  assert.equal((await read('/p/' + code)).status, 200)
  assert.equal((await read('/link', {}, { method: 'POST', body: 'https://youtu.be/jNQXAC9IVRw' })).body.toString(), '/jNQXAC9IVRw')
  const shared = await read('/receive', {}, { method: 'POST', body: 'url=https://a.test&text=' + 'x'.repeat(200_000) })
  assert.deepEqual([shared.status, shared.headers.get('location')], [303, '/#share=https%3A%2F%2Fa.test'])
  assert.ok((await Promise.all(stuck)).every(({ status }) => status === 503))
})

test('a crowd of crawlers gets previews and then links, and leaves little memory in use', async t => {
  const { read, memory } = await site(t, { web: async url => {
    await sleep(300)
    return embed(url) ? new Response('') : new Response(page + ' '.repeat(5e5))
  } })
  const crowd = await Promise.all(Array.from({ length: 90 }, (_, i) => read('/p/CmUv48D' + (10 + i) + 'xd')))
  const count = wanted => crowd.filter(({ status }) => status === wanted).length
  assert.ok(count(200) > 0 && count(307) > 0 && count(200) + count(307) === 90, count(200) + ' previews')
  const kept = await memory()
  assert.ok(kept.length > 0)
  assert.ok(kept.reduce((sum, { memory }) => sum + memory, 0) <= 16 << 20)
})
