import { execFile } from 'node:child_process'
import { test } from 'node:test'
import { fileURLToPath } from 'node:url'
import { promisify } from 'node:util'
import { unstable_startWorker as startWorker } from 'wrangler'

const root = fileURLToPath(new URL('..', import.meta.url))

test('the files, short links and redirects work the way Wrangler serves them', async t => {
  const site = await startWorker({
    config: root + 'wrangler.toml', dev: { server: { hostname: '127.0.0.1', port: 0 }, watch: false, remote: false, logLevel: 'error' }
  })
  t.after(() => site.dispose())
  const { origin } = await site.url
  await promisify(execFile)('python3', [root + 'scripts/verify.py', '--url', origin, '--previews'])
})
