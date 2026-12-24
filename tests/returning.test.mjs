import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { test } from 'node:test'
import { fileURLToPath } from 'node:url'
import { browser, host, until } from './browser.mjs'
import { sleep } from './site.mjs'

const assets = fileURLToPath(new URL('../assets', import.meta.url))
const broken = "export default 'AAAA'"

async function visitor(t) {
  const site = await host(t, assets)
  const tab = await browser(t)
  await tab.open(site.url)
  await tab.run('navigator.serviceWorker.ready.then(() => {})')
  return { site, ...tab }
}

test('a returning visitor opens links without the site and gets a working new parser by clicking', async t => {
  const { site, open } = await visitor(t)
  site.offline = true
  assert.equal(await open(site.url + '/x/jack/20?s=19'), 'https://x.com/jack/status/20')
  site.offline = false

  async function click(wanted) {
    site.asked.length = 0
    assert.equal(await open(site.url + '/x/jack/21'), wanted)
    await until(async () => site.asked.includes('/parser.wasm.js'))
    await sleep(500)
    assert.ok(!site.asked.includes('/x/jack/21'))
  }
  const [today, renewed] = ['https://x.com/jack/status/21', 'https://x.com/jack/status/21?new']
  site.changed = { 'parser.wasm.js': broken }
  await click(today)
  const parser = await readFile(assets + '/parser.js', 'utf8')
  site.changed = { 'parser.js': parser.replace(/(call\('destination'.*\))/, "$1.then(url => url + '?new')") }
  await click(today)
  await click(renewed)
})

test('the builder asks the site when a browser cannot run the parser', async t => {
  const site = await host(t, assets)
  site.changed = { 'parser.wasm.js': broken, link: '/x/jack/20' }
  const { open, run } = await browser(t)
  await open(site.url)
  await until(() => run('document.readyState === "complete"'))
  await run(`{
    document.querySelector('input').value = 'https://x.com/jack/status/20?s=19'
    document.querySelector('form').requestSubmit()
  }`)
  await until(async () => await run('document.querySelector("input").value') === site.url + '/x/jack/20')
})

test('the service worker keeps shared text on the device and leaves other requests to the site', async t => {
  const { site, open, run } = await visitor(t)
  const link = 'https://soundcloud.com/excision/robokitty?x=1&y=a+b#t=1:23'
  for (const [fields, wanted] of [
    [{ url: link }, link],
    [{ title: 'Robo Kitty', text: 'Robo Kitty\n' + link }, link],
    [{ title: link }, link],
    [{ text: '見て(' + link + ').' }, link],
    [{ text: 'Just text' }, '']
  ]) {
    await open(site.url)
    await until(() => run('document.readyState === "complete"'))
    await run(`{
      const form = document.body.appendChild(document.createElement('form'))
      form.method = 'POST'
      form.action = '/receive'
      form.noValidate = true
      for (const [name, value] of Object.entries(${JSON.stringify(fields)})) {
        const input = form.appendChild(document.createElement('textarea'))
        Object.assign(input, { name, value })
      }
      form.submit()
    }`)
    const shown = 'document.querySelector("input").value + document.querySelector("output").textContent'
    await until(async () => await run(shown) === (wanted || 'Share a public link from another app.'))
  }
  assert.ok(!site.asked.includes('/receive'))
  for (const path of ['/index.md', '/example.org/a', '/on.soundcloud.com/Token', '/media/instagram/abc/1.jpg']) {
    assert.equal(await open(site.url + path), site.url + path)
    assert.ok(site.asked.includes(path))
  }
})
