import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { test } from 'node:test'
import { fileURLToPath } from 'node:url'
import { browser, host, until } from './browser.mjs'

const assets = fileURLToPath(new URL('../assets', import.meta.url))
const look = `[
  document.documentElement.classList.contains('blood'), document.querySelector('main > img').getAttribute('src'),
  document.querySelector('#heal').hidden, location.hash, document.querySelectorAll('.flood').length
]`

test('the page floods with blood on a click and heals again', async t => {
  const site = await host(t, assets)
  const { open, run } = await browser(t)
  await open(site.url)
  await until(() => run('document.readyState === "complete" && !!document.querySelector("#vein").onclick'))
  assert.deepEqual(await run(look), [false, '/icon.svg', true, '', 0])
  assert.ok(!site.asked.includes('/blood.js'), 'Nobody pays for the easter egg before using it')
  await run('document.querySelector("#vein").click()')
  await until(() => run('!document.querySelector("#heal").hidden'))
  assert.deepEqual(await run(look), [true, '/blood.svg', false, '#blood', 0])
  assert.match(await run('document.title'), /Written in Blood/)
  await run('document.querySelector("#heal").click()')
  await until(() => run('!document.documentElement.classList.contains("blood") && !document.querySelector(".flood")'))
  assert.deepEqual(await run(look), [false, '/icon.svg', true, '', 0])
  assert.equal(await run('document.title'), 'Sharing is Caring | Link previews for Discord, Slack and Telegram')
})

test('an address with #blood opens the red page at once', async t => {
  const site = await host(t, assets)
  const { open, run } = await browser(t)
  await open(site.url + '/#blood')
  await until(() => run('!document.querySelector("#heal").hidden'))
  assert.deepEqual(await run(look), [true, '/blood.svg', false, '#blood', 0])
  const page = await readFile(assets + '/blood.html', 'utf8')
  assert.match(page, /og:image" content="https:\/\/sharing\.sh\/blood\.png"/)
  assert.match(page, /location\.replace\('\/#blood'\)/)
})
