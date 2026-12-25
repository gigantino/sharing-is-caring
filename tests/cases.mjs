import assert from 'node:assert/strict'
import { test } from 'node:test'
import { site } from './site.mjs'

const agents = {
  click: 'Mozilla/5.0 (X11; Linux x86_64)',
  phone: 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_5 like Mac OS X)',
  discord: 'Discordbot/2.0',
  slack: 'Slackbot-LinkExpanding 1.0 (+https://api.slack.com/robots)',
  telegram: 'TelegramBot (like TwitterBot)',
  twitter: 'Twitterbot/1.0'
}
const appLink = /on\.soundcloud\.com|\/s\/|\bv[mt]\.tiktok\.com|tiktok\.com\/t\//
const entities = { amp: '&', lt: '<', gt: '>', quot: '"', '#39': "'", '#x27': "'" }

export const go = (location, status = 302) => new Response(null, { status, headers: { location } })
export const image = () => new Response(new Uint8Array(8), { headers: { 'content-type': 'image/png' } })
export const meta = tags => '<head>' + Object.entries(tags).map(([name, content]) =>
  `<meta ${name.includes(':') ? 'property' : 'name'}="${name}" content="${content}">`).join('') + '</head>'
export const embedded = data => `<script data-target="react-app.embeddedData">${JSON.stringify(data)}</script>`

function respond(answer) {
  if (answer instanceof Response) return answer
  if (typeof answer === 'number') return new Response(null, { status: answer })
  if (typeof answer === 'string' || answer instanceof Uint8Array) return new Response(answer)
  return Response.json(answer)
}

function upstream(pages) {
  return async (url, request) => {
    const address = url.host + url.pathname
    const key = Object.keys(pages).find(key => key.endsWith('*') ? address.startsWith(key.slice(0, -1)) : key === address)
    const page = pages[key] ?? 503
    return respond(typeof page === 'function' ? await page(url, request) : page)
  }
}

function parts(component) {
  assert.equal(component.type, 17)
  assert.ok(Number.isInteger(component.accent_color))
  const media = ({ media, description }) => `[${media.url}]` + (description ? ' ' + description : '')
  const lines = component.components.flatMap(part => ({
    1: () => [part.components.map(({ label, url }) => `[${label}](${url})`).join(' · ')],
    9: () => [...part.components.map(({ content }) => content), media(part.accessory)],
    10: () => [part.content],
    12: () => part.items.map(media)
  })[part.type]())
  return ['accent #' + component.accent_color.toString(16).padStart(6, '0'), ...lines]
}

function crawled(html, reader) {
  const text = html.replace(/&(amp|lt|gt|quot|#39|#x27);/g, (_, name) => entities[name])
  const tags = [...text.matchAll(/<meta (?:property|name)="([^"]+)" content="([^]*?)">/g)].map(([, name,
    content]) => name + ' ' + content)
  assert.ok(tags.includes('robots noindex'))
  const [, raw] = html.match(/<script id="discord:component-embed" type="application\/json">(.*?)<\/script>/) ?? []
  if (raw) {
    assert.ok(reader === 'discord' || reader === 'card', 'Only Discord reads components')
    assert.ok(Buffer.byteLength(raw) <= 3000, 'Discord ignores longer components')
  }
  return [...tags, ...raw ? parts(JSON.parse(raw).component) : []].join('\n')
}

function submitted({ component, ...rest }) {
  return [...parts(component), ...Object.entries(rest).map(([name, value]) =>
    typeof value === 'string' ? name + ' ' + value : Object.entries(value).map(([key, field]) =>
      key + ' ' + (typeof field === 'string' ? field : JSON.stringify(field))).join('\n'))].join('\n')
}

async function drawn(worker, text) {
  const [, address, description] = text.match(/^\[(\S+\/card\/\S+)\] ([^]+)/m) ?? assert.fail('No card in ' + text)
  const { status, headers, body } = await worker.read(address, { 'User-Agent': 'Discordbot/2.0' })
  assert.equal(status, 200, address)
  assert.equal(headers.get('content-type'), 'image/png')
  assert.equal(headers.get('x-content-type-options'), 'nosniff')
  assert.match(headers.get('cache-control'), /^public, max-age=\d+$/)
  assert.equal(body.readUInt32BE(16), 1280)
  assert.ok(body.readUInt32BE(20) <= 1280 && body.length < 150 * 1024)
  return address + '\n' + description
}

async function look(worker, reader, input) {
  const posted = reader === 'link' || reader === 'preview'
  const agent = { 'User-Agent': agents[reader] ?? agents.discord }
  const asked = worker.calls.length
  const { status, headers, body } = posted
    ? await worker.read('/' + reader, agent, { method: 'POST', body: input }) : await worker.read(input, agent)
  const text = body.toString()
  const answer = { status, goes: headers.get('location'), text }
  const kept = headers.get('cache-control')
  const person = reader === 'click' || reader === 'phone'
  if (person && !appLink.test(input)) assert.equal(worker.calls.length, asked, 'A click never waits for another site')
  if (status === 307 && reader !== 'image') assert.equal(kept, person ? 'private, max-age=86400' : 'no-store')
  if (status === 503) assert.equal(kept, 'no-store')
  if (status !== 200 || reader === 'link' || reader === 'image') return answer
  assert.equal(kept, 'no-store')
  if (reader === 'preview') return { ...answer, text: submitted(JSON.parse(text)) }
  const page = crawled(text, reader)
  return { ...answer, text: reader === 'card' ? await drawn(worker, page) : page }
}

function compare(step, { status, goes, text }, wanted) {
  if (typeof wanted === 'number') return assert.equal(status, wanted, step + ' went to ' + goes)
  if (typeof wanted === 'string' && goes) return assert.equal(goes, wanted, step)
  if (typeof wanted === 'string') return assert.equal(text, wanted, step)
  assert.equal(status, 200, step + ' went to ' + goes)
  for (const part of wanted.flat()) {
    if (part instanceof RegExp) assert.match(text, part, step)
    else if (part.startsWith('!')) assert.ok(!text.includes(part.slice(1)), step + ' shows ' + part.slice(1) + ' in\n' + text)
    else assert.ok(text.includes(part), step + ' lacks ' + part + ' in\n' + text)
  }
}

const tweeted = tweet => () => typeof tweet === 'number'
  ? Response.json({ result: { status: tweet } })
  : Response.json({ result: { body: JSON.stringify(tweet) } })

export function cases(name, table) {
  for (const [title, { web = {}, tweet = 503, asks = {}, ...steps }] of Object.entries(table)) {
    test(name + ': ' + title, async t => {
      const worker = await site(t, { web: upstream(web), browser: tweeted(tweet) })
      for (const [step, wanted] of Object.entries(steps)) {
        const space = step.indexOf(' ')
        compare(step, await look(worker, step.slice(0, space), step.slice(space + 1)), wanted)
      }
      for (const [address, times] of Object.entries(asks)) {
        assert.equal(worker.calls.filter(call => call.startsWith(address)).length, times, address + ' in ' + worker.calls)
      }
    })
  }
}
