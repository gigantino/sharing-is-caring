import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import { meta } from '../cases.mjs'
import { site } from '../site.mjs'

const spec = JSON.parse(readFileSync(new URL('../../assets/openapi.json', import.meta.url)))
const { schemas } = spec.components
const short = 'https://sharing.sh/x/jack/20'
const long = 'https://x.com/jack/status/20?s=19'
const json = { 'Content-Type': 'application/json' }

async function api(t, web) {
  const { read, calls } = await site(t, { web })
  const ask = async (path, body, headers = {}) => {
    const options = body === undefined ? {} : { method: 'POST', body }
    const answer = await read('/api/' + path, { 'User-Agent': 'curl/8', ...headers }, options)
    assert.equal(answer.headers.get('access-control-allow-origin'), '*')
    const text = answer.body.toString()
    return { ...answer, text, data: answer.headers.get('content-type')?.startsWith('application/json') ? JSON.parse(text) : undefined }
  }
  return { ask, read, calls }
}

test('you get back the format you send', async t => {
  const { ask, calls } = await api(t)
  assert.equal((await ask('link', long)).text, short + '\n')
  assert.equal((await ask('link', long, { 'Content-Type': 'application/x-www-form-urlencoded' })).text, short + '\n')
  assert.equal((await ask('link', 'url=' + encodeURIComponent(long))).text, short + '\n')
  assert.equal((await ask('link', long, { Accept: 'application/json' })).data.url, short)
  assert.equal((await ask('link?url=' + long, undefined, { Accept: 'text/plain' })).text, short + '\n')
  const { data } = await ask('link', JSON.stringify({ url: long, languages: ['sv', 'es'] }), json)
  assert.deepEqual([data.url, data.original, data.site, data.languages],
    ['https://sharing.sh/sv,es/x/jack/20', 'https://x.com/jack/status/20', 'X', ['sv', 'es']])
  assert.deepEqual(calls, [])
})

test('a link in the address may stay as it is', async t => {
  const { ask } = await api(t)
  for (const [query, wanted] of [
    ['url=https://youtu.be/jNQXAC9IVRw?si=abc&t=5s', '/jNQXAC9IVRw?t=5'],
    ['url=' + encodeURIComponent('https://github.com/o/r/blob/dev/a.rs#L2-L4'), '/gh/o/r/b/dev/a.rs?L2-L4'],
    ['languages=sv,es&url=' + long, '/sv,es/x/jack/20'],
    ['url=' + encodeURIComponent(long) + '&languages=sv', '/sv/x/jack/20'],
    ['languages=sv&url=https://hf.co/o/r', '/hf/o/r'],
    ['url=' + short, '/x/jack/20'],
    ['url=/x/jack/20', '/x/jack/20']
  ]) assert.equal((await ask('link?' + query)).data?.url, 'https://sharing.sh' + wanted, query)
  const { headers, data } = await ask('link?url=' + long)
  assert.match(headers.get('cache-control'), /^public, max-age=\d+$/)
  assert.equal(new URL(data.preview).searchParams.get('url'), short)
})

test('a list keeps its order and the links we do not know', async t => {
  const { ask } = await api(t)
  const list = [long, 'https://example.org/a', 'https://redd.it/173399']
  assert.equal((await ask('link', list.join('\r\n') + '\n\n')).text, [short, list[1], 'https://sharing.sh/rd/173399', ''].join('\n'))
  const { data: { links } } = await ask('link', JSON.stringify({ urls: list }), json)
  assert.deepEqual(links.map(link => link.url ?? link.error.code), [short, 'unsupported_url', 'https://sharing.sh/rd/173399'])
  assert.equal((await ask('link', Array(26).fill(long).join('\n'))).status, 400)
})

test('every mistake says what went wrong and what to try', async t => {
  const { ask } = await api(t)
  const { enum: codes } = schemas.Problem.properties.code
  for (const [path, body, headers, status, code] of [
    ['link', undefined, {}, 400, 'missing_url'],
    ['link?url=', undefined, {}, 400, 'missing_url'],
    ['link', '{}', json, 400, 'missing_url'],
    ['link', '{oops', json, 400, 'bad_json'],
    ['link?url=https://example.org/a', undefined, {}, 400, 'unsupported_url'],
    ['link?languages=xx&url=' + long, undefined, {}, 400, 'languages'],
    ['link', JSON.stringify({ url: 'https://x.com/' + 'a'.repeat(4096) }), json, 413, 'too_large'],
    ['link', '{"url":"' + 'a'.repeat(65536) + '"}', json, 413, 'too_large'],
    ['link?url=https://vm.tiktok.com/abc', undefined, {}, 503, 'unavailable'],
    ['preview?url=https://example.org/a', undefined, {}, 400, 'unsupported_url'],
    ['preview?url=https://bsky.app/profile/a.test/post/3n4dna47nzk2g', undefined, {}, 404, 'no_preview'],
    ['preview', JSON.stringify({ urls: [long] }), json, 400, 'one_at_a_time'],
    ['nothing', undefined, {}, 404, 'unknown_endpoint']
  ]) {
    const answer = await ask(path, body, headers)
    assert.deepEqual([answer.status, answer.data?.error.code], [status, code], path + ' ' + answer.text)
    assert.ok(codes.includes(code) && answer.data.error.message)
    assert.equal(answer.headers.get('cache-control'), 'no-store')
  }
  const { status, text } = await ask('link', 'https://example.org/a')
  assert.equal(status, 400)
  assert.match(text, /^We can't share that link yet\.\nWe know X, /)
})

test('a preview is the post itself, as the API description says', async t => {
  const about = {
    ownerLogin: 'o', repoName: 'r', repo: { ownerId: 9 }, description: 'A tiny library', stargazerCount: 5200, forksCount: 1
  }
  const { ask } = await api(t, ({ host, pathname }) => {
    if (pathname.endsWith('/_sidebar/about')) return Response.json(about)
    if (pathname.endsWith('/_sidebar/languages')) return Response.json({ languages: [{ name: 'Rust', percentage: 80.4, color: '#dea584' }] })
    return host + pathname === 'github.com/o/r' ? new Response(meta({})) : new Response(null, { status: 503 })
  })
  const { status, data } = await ask('preview?url=https://github.com/o/r')
  assert.equal(status, 200)
  assert.deepEqual([data.url, data.title, data.text, data.github.stars, data.github.languages],
    ['https://sharing.sh/gh/o/r', 'o/r', 'A tiny library', 5200, [{ name: 'Rust', percent: 80.4 }]])
  assert.match(data.image, /^https:\/\/sharing\.sh\/card\/v6\/gh\/o\/r\.png/)
  assert.equal(data.component.type, 17)
  const described = schemas.Preview.allOf.flatMap(part =>
    Object.keys((part.$ref ? schemas[part.$ref.split('/').pop()] : part).properties))
  for (const key of Object.keys(data)) assert.ok(described.includes(key), key + ' is not described')
  assert.equal((await ask('preview', 'https://github.com/o/r')).text, 'o/r\n\nA tiny library\n\nhttps://sharing.sh/gh/o/r\n')
})

test('/api explains itself, and browsers may ask from any site', async t => {
  const { read } = await api(t)
  const help = await read('/api', { 'User-Agent': 'curl/8', Accept: '*/*' })
  assert.equal(help.status, 200)
  assert.match(help.body.toString(), /curl https:\/\/sharing\.sh\/api\/link -d/)
  const page = await read('/api', { 'User-Agent': 'Mozilla/5.0', Accept: 'text/html,*/*' })
  assert.deepEqual([page.status, page.headers.get('location')], [307, '/developers'])
  const { status, headers } = await read('/api/link', { Origin: 'https://example.org' }, { method: 'OPTIONS' })
  assert.equal(status, 204)
  assert.match(headers.get('access-control-allow-headers'), /Content-Type/)
})
