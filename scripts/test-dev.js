import { execFile } from 'node:child_process'
import { promisify } from 'node:util'
import { unstable_startWorker as startWorker } from 'wrangler'

const site = await startWorker({
  config: 'wrangler.toml',
  dev: { server: { hostname: '127.0.0.1', port: 0 }, watch: false }
})
try {
  const url = await site.url
  const { stdout } = await promisify(execFile)('python3', ['scripts/verify.py', '--local'], {
    env: { ...process.env, SPELTER_URL: url.origin }
  })
  process.stdout.write(stdout)
} finally {
  await site.dispose()
}
