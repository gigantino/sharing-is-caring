import assert from 'node:assert/strict'
import { generateKeyPairSync, sign } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import { Miniflare } from 'miniflare'

const read = path => readFileSync(new URL('../' + path, import.meta.url))

test('the bot answers signed requests and asks sharing.sh about app links', async t => {
  const { publicKey, privateKey } = generateKeyPairSync('ed25519')
  const asked = []
  const bot = new Miniflare({
    cf: false,
    workers: [{
      config: {
        name: 'discord',
        compatibilityDate: '2026-10-01',
        env: { DISCORD_PUBLIC_KEY: { type: 'text', value: publicKey.export({ format: 'der', type: 'spki' }).subarray(-32).toString('hex') } },
        manifest: {
          mainModule: 'discord/worker.js',
          modules: {
            'discord/worker.js': { type: 'esm', contents: read('discord/worker.js').toString() },
            'build/discord/bot.wasm': { type: 'wasm', contents: read('build/discord/bot.wasm') }
          }
        }
      },
      dev: { outboundService: { type: 'fetcher', handler: async request => {
        asked.push([request.url, await request.json()])
        return Response.json({ links: [{ url: 'https://sharing.sh/tt/1' }] })
      } } }
    }]
  })
  t.after(() => bot.dispose())
  const send = async (interaction, time = '1') => {
    const body = JSON.stringify(interaction)
    const signature = sign(null, Buffer.from('1' + body), privateKey).toString('hex')
    const headers = { 'X-Signature-Ed25519': signature, 'X-Signature-Timestamp': time }
    return bot.dispatchFetch('https://bot.test', { method: 'POST', headers, body })
  }
  const share = link => ({ type: 2, token: 'a', member: { roles: [] }, data: { id: '5', name: 'share', options: [{ type: 3, name: 'link', value: link }] } })
  const content = async link => (await (await send(share(link))).json()).data.content

  assert.deepEqual(await (await send({ type: 1 })).json(), { type: 1 })
  assert.equal((await send({ type: 1 }, '2')).status, 401)
  assert.equal(await content('https://x.com/jack/status/20'), 'https://sharing.sh/x/jack/20')
  assert.deepEqual(asked, [])
  assert.equal(await content('https://vm.tiktok.com/a'), 'https://sharing.sh/tt/1')
  assert.deepEqual(asked, [['https://sharing.sh/api/link', { urls: ['https://vm.tiktok.com/a'], languages: [] }]])
})
