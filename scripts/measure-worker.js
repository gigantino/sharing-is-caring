// Pass one or more directories containing the built index.js and index_bg.wasm.
// Run batches inside workerd so the harness only crosses HTTP once per batch.
import { readFileSync } from 'node:fs'
import { Miniflare } from 'miniflare'

const batch = 1200
const rounds = 31
const runner = `
import Sharing from './index.js'
const paths = ['/x/20', '/sv,es/jNQXAC9IVRw?t=5', '/p/CmUv48DLvxd?i=2',
  '/b/bsky.app/3n4dna47nzk2g', '/x.com/jack/status/20?s=19', '/www.instagram.com/reel/Dg4LBFxBQFx/?cnvx=discard']
const headers = { 'user-agent': 'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/145.0.0.0 Safari/537.36' }

export default {
  async fetch(_, env, ctx) {
    const site = new Sharing(ctx, env)
    for (let i = 0; i < ${batch}; i++) {
      const request = new Request('https://sharing.sh' + paths[i % paths.length], { headers })
      const response = await site.fetch(request)
      if (response.status !== 307 || !response.headers.get('Location')) throw Error('Expected redirect')
    }
    return new Response('ok')
  }
}`

function worker(dir) {
  const modules = {
    'bench.js': { type: 'esm', contents: runner },
    'index.js': { type: 'esm', contents: readFileSync(dir + '/index.js', 'utf8') },
    'index_bg.wasm': { type: 'wasm', contents: readFileSync(dir + '/index_bg.wasm') }
  }
  return new Miniflare({ cf: false, workers: [{
    config: {
      name: 'sharing-benchmark', compatibilityDate: '2026-10-01',
      manifest: { mainModule: 'bench.js', modules },
      env: { FXTWITTER_COUNTS: { type: 'text', value: 'false' } }
    },
    dev: { outboundService: { type: 'fetcher', handler() { throw Error('Unexpected provider request') } } }
  }] })
}

const dirs = process.argv.length > 2 ? process.argv.slice(2) : ['build']
const runs = dirs.map(dir => ({ dir, site: worker(dir), samples: [] }))
try {
  for (let i = -5; i < rounds; i++) {
    for (const { site, samples } of runs) {
      const start = performance.now()
      const response = await site.dispatchFetch('https://sharing.sh/bench')
      if (await response.text() !== 'ok') throw Error('Benchmark request failed')
      if (i >= 0) samples.push((performance.now() - start) * 1000 / batch)
    }
    runs.reverse()
  }
  for (const { dir, samples } of runs) {
    samples.sort((a, b) => a - b)
    const median = samples[Math.floor(rounds / 2)]
    console.log(dir, median.toFixed(2), 'µs/request, median of', rounds, 'batches of', batch)
  }
} finally {
  await Promise.all(runs.map(run => run.site.dispose()))
}
