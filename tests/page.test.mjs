import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { test } from 'node:test'
import { fileURLToPath } from 'node:url'
import { browser, host, until } from './browser.mjs'
import { sleep } from './site.mjs'

const assets = fileURLToPath(new URL('../assets', import.meta.url))
const broken = "export default 'AAAA'"
const loaded = 'document.readyState === "complete"'
const field = 'document.querySelector("input").value'
const said = 'document.querySelector("output").textContent'
const type = (text, inputType) => `{
  const field = document.querySelector('input')
  field.value = ${JSON.stringify(text)}
  field.dispatchEvent(new InputEvent('input', { inputType: '${inputType}' }))
}`
const click = name => `document.querySelector(${JSON.stringify(name)}).click()`

async function visitor(t, changed = {}) {
  const site = await host(t, assets)
  Object.assign(site.changed, changed)
  const tab = await browser(t)
  await tab.open(site.url)
  await until(() => tab.run(loaded))
  const shows = (code, wanted) => until(async () => await tab.run(code) === wanted)
  return { site, ...tab, shows }
}

test('the builder picks lines and languages, copies and shows a preview', async t => {
  const card = '<div class="choice"><input type="radio" name="format" checked><input type="radio" name="format" value="other"></div>'
    + '<article class="discord">Card</article><article class="other"><p class="citation">Source.</p><button data-copy=".citation">Copy citation</button></article>'
  const { site, run, shows } = await visitor(t, { preview: card })
  const visible = name => `document.querySelector(${JSON.stringify(name)})?.checkVisibility() ?? false`
  await run(type('https://github.com/o/r/blob/dev/cli%2Fui.blood#L21-L23', 'insertFromPaste'))
  await shows('document.querySelector("#lines span").textContent', 'Lines 21–23')
  assert.deepEqual(await run(`[${visible('#translate')}, ${visible('#lines')}]`), [false, true])
  await run(click('#lines'))
  await run('document.querySelector("#start").value = 3; document.querySelector("#end").value = ""')
  await run(click('#range [type=submit]'))
  await shows(field, site.url + '/gh/o/r/b/dev/cli/ui.blood?L3')
  await shows('document.querySelector("#lines span").textContent', 'Line 3')
  await run(click('#clear-lines'))
  await shows(field, site.url + '/gh/o/r/b/dev/cli/ui.blood')

  await run(type('https://x.com/jack/status/20?s=19', 'insertFromPaste'))
  await shows(visible('#translate'), true)
  await run(click('#translate'))
  await run(`{
    document.querySelector('#first').value = 'sv'
    document.querySelector('#second').value = 'es'
    document.querySelector('#second').dispatchEvent(new Event('change', { bubbles: true }))
  }`)
  await run(click('#apply'))
  await shows('document.querySelector("#translate span").textContent', 'Swedish + Spanish')
  await run('document.querySelector("form").requestSubmit()')
  await shows(field, site.url + '/sv,es/x/jack/20')
  await until(() => run(`${said}.startsWith('Link copied') || ${said}.startsWith('Copy the selected')`))
  await run(click('#translate'))
  await run(click('#reset'))
  await shows(field, site.url + '/x/jack/20')

  await run(click('#preview'))
  await shows(visible('#content .discord'), true)
  assert.equal(await run(visible('#content .other')), false)
  await run(click('#content [value=other]'))
  assert.deepEqual(await run(`[${visible('#content .discord')}, ${visible('#content .other')}]`), [false, true])
  await run(click('[data-copy]'))
  await until(() => run('/^Cop(ied|y the)/.test(document.querySelector("[data-copy]").textContent)'))
  await run(click('[aria-label="Close preview"]'))
  await shows('document.querySelector("#content").childNodes.length', 0)

  await run(type('https://example.org/a', 'insertFromPaste'))
  await run('document.querySelector("form").requestSubmit()')
  await shows(said, 'Use a supported public link.')
  assert.ok(!site.asked.includes('/link'))
})

test('chosen languages stay while a link is edited, not for the next link', async t => {
  const { site, run, shows } = await visitor(t)
  const label = 'document.querySelector("#translate span").textContent'
  await run(`${type(site.url + '/sv,fr/x/20?s=1', 'insertFromPaste')}; document.querySelector('form').requestSubmit()`)
  await shows(field, site.url + '/sv,fr/x/20')
  await shows(label, 'Swedish + French')
  await run(type(site.url + '/x/jack/20', 'insertFromPaste'))
  await shows(label, 'Translate preview')
  await run('document.querySelector("#first").value = "es"')
  for (const [text, how, wanted] of [
    ['https://hf.co/blog/x', 'deleteContentBackward', 'es'], ['https://hf.co/blog/xy', 'insertText', 'es'], ['https://x.com/jack/status/20', 'insertFromPaste', '']
  ]) {
    await run(type(text, how))
    await sleep(100)
    assert.equal(await run('document.querySelector("#first").value'), wanted, text)
  }
})

test('the page floods with blood on a click and heals again', async t => {
  const { site, open, run, shows } = await visitor(t)
  const look = `[document.documentElement.classList.contains('blood'), location.hash, document.title.includes('🩸'), document.querySelectorAll('.flood').length]`
  assert.ok(!site.asked.includes('/blood.js'), 'Nobody pays for the easter egg before using it')
  await run(click('#vein'))
  await until(() => run('!document.querySelector("#heal").hidden && !document.querySelector(".flood")'))
  assert.deepEqual(await run(look), [true, '#blood', true, 0])
  await run(click('#heal'))
  await until(() => run('document.querySelector("#heal").hidden && !document.querySelector(".flood")'))
  assert.deepEqual(await run(look), [false, '', false, 0])
  await open('about:blank')
  await open(site.url + '/#blood')
  await shows('!document.querySelector("#heal").hidden', true)
  assert.match(await readFile(assets + '/blood.html', 'utf8'), /location\.replace\('\/#blood'\)/)
})

test('a returning visitor opens links without the site and gets a working new parser by clicking', async t => {
  const { site, open, run } = await visitor(t)
  await run('navigator.serviceWorker.ready.then(() => {})')
  site.offline = true
  assert.equal(await open(site.url + '/x/jack/20?s=19'), 'https://x.com/jack/status/20')
  site.offline = false

  async function visit(wanted) {
    site.asked.length = 0
    assert.equal(await open(site.url + '/x/jack/21'), wanted)
    await until(async () => site.asked.includes('/parser.wasm.js'))
    await sleep(500)
    assert.ok(!site.asked.includes('/x/jack/21'))
  }
  const [today, renewed] = ['https://x.com/jack/status/21', 'https://x.com/jack/status/21?new']
  site.changed = { 'parser.wasm.js': broken }
  await visit(today)
  const parser = await readFile(assets + '/parser.js', 'utf8')
  site.changed = { 'parser.js': parser.replace(/(call\('destination'.*\))/, "$1.then(url => url + '?new')") }
  await visit(today)
  await visit(renewed)
})

test('the builder asks the site when a browser cannot run the parser', async t => {
  const { site, run, shows } = await visitor(t, { 'parser.wasm.js': broken, link: '/x/jack/20' })
  await run(type('https://x.com/jack/status/20?s=19', 'insertFromPaste'))
  await run('document.querySelector("form").requestSubmit()')
  await shows(field, site.url + '/x/jack/20')
})

test('the service worker keeps shared text on the device and leaves other requests to the site', async t => {
  const { site, open, run, shows } = await visitor(t)
  await run('navigator.serviceWorker.ready.then(() => {})')
  const link = 'https://soundcloud.com/excision/robokitty?x=1&y=a+b#t=1:23'
  for (const [fields, wanted] of [
    [{ title: 'Robo Kitty', text: 'Robo Kitty\n' + link }, link], [{ text: '見て(' + link + ').' }, link], [{ text: 'Just text' }, '']
  ]) {
    await open(site.url)
    await until(() => run(loaded))
    await run(`{
      const form = document.body.appendChild(document.createElement('form'))
      Object.assign(form, { method: 'POST', action: '/receive' })
      for (const [name, value] of Object.entries(${JSON.stringify(fields)})) {
        Object.assign(form.appendChild(document.createElement('textarea')), { name, value })
      }
      form.submit()
    }`)
    await shows(field + ' + ' + said, wanted || 'Share a public link from another app.')
  }
  assert.ok(!site.asked.includes('/receive'))
  for (const path of ['/index.md', '/example.org/a', '/on.soundcloud.com/Token', '/media/instagram/abc/1.jpg']) {
    assert.equal(await open(site.url + path), site.url + path)
    assert.ok(site.asked.includes(path))
  }
})

test('the developer page shows a sample and the answer', async t => {
  const { site, open, run, shows } = await visitor(t, { 'api/preview': '{"title": "a <b>", "stars": 5}' })
  await open(site.url + '/developers.html')
  await shows('document.querySelector("#answer").textContent', '{"title": "a <b>", "stars": 5}')
  assert.deepEqual(await run('Array.from(document.querySelectorAll("#answer span"), span => span.className)'), ['key', 'text', 'key', 'other'])
  await run(click('[value=python]'))
  assert.match(await run('document.querySelector("#code").textContent'), /^import requests/)
})
