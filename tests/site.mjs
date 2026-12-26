import { readFileSync } from 'node:fs'
import { Miniflare } from 'miniflare'

const build = new URL(process.env.BUILD ? 'file://' + process.env.BUILD + '/' : '../build/', import.meta.url)
const built = name => readFileSync(new URL(name, build))
export const fixture = path => readFileSync(new URL('fixtures/' + path, import.meta.url))
export const sleep = ms => new Promise(resolve => setTimeout(resolve, ms))
export const stalled = (status = 200) => new Response(new ReadableStream({
  start(controller) { controller.enqueue(new Uint8Array(10).fill(32)) },
  pull() { return new Promise(() => {}) }
}), { status })

const main = `
import Site, { PublicPost as Base } from './index.js'
import { inspect } from './sandbox.js'

const send = (path, body) => fetch('https://test.invalid' + path, { method: 'POST', body: JSON.stringify(body) })
const limiter = name => ({ limit: async () => ({ success: (await send('/limit', { name })).ok }) })
const frame = async (body, width, { time }) => send('/frame', { width, time, bytes: (await new Response(body).arrayBuffer()).byteLength })
const fakes = {
  MEDIA: { input: body => ({ transform: ({ width }) => ({ output: options => ({ response: () => frame(body, width, options) }) }) }) },
  BROWSER: { script: (code, options) => send('/script', { engine: options.browser ?? 'chromium' }), closeSession: id => send('/close', { id }) },
  LAUNCHES: limiter('LAUNCHES'), STATELESS: limiter('STATELESS'), VERSION: { id: 'test' }
}

const now = Date.now
let shift = 0
Date.now = () => now() + shift

const kept = []
const open = caches.open.bind(caches)
Object.defineProperty(caches, 'open', { value: async name => {
  const cache = await open(name)
  const put = cache.put.bind(cache)
  Object.defineProperty(cache, 'put', { value: (key, response) => { kept.push([name, key]); return put(key, response) } })
  return cache
} })

export class PublicPost extends Base {
  constructor(ctx, env) { super(ctx, { ...env, ...fakes }) }
}

export default {
  async fetch(request, env, ctx) {
    const { hostname, pathname, searchParams } = new URL(request.url)
    if (hostname !== 'control.invalid') return Site.fetch(request, { ...env, ...fakes }, ctx)
    if (pathname === '/memory') return Response.json(inspect())
    if (pathname === '/kept') return Response.json(kept)
    if (pathname === '/forget') return Response.json(await Promise.all(kept.splice(0).map(async ([name, key]) => (await open(name)).delete(key))))
    if (pathname === '/later') return Response.json(shift += 1000 * searchParams.get('seconds'))
    const cache = await open(searchParams.get('cache'))
    if (request.method === 'GET') return await cache.match(searchParams.get('key')) ?? new Response(null, { status: 404 })
    await cache.put(searchParams.get('key'), new Response(request.body, { headers: { 'Cache-Control': 'public, max-age=3600' } }))
    return new Response(null, { status: 204 })
  }
}
`
const inspect = `
const PAINT = 0xa5
export function inspect() {
  return idle.map(({ wasm }) => {
    const top = wasm.__stack_pointer.value
    const stack = new Uint8Array(wasm.memory.buffer, 0, top)
    const painted = stack[1024] === PAINT
    const used = painted ? top - stack.findIndex((byte, at) => at >= 1024 && byte !== PAINT) : 0
    stack.fill(PAINT, 1024, top)
    return { memory: wasm.memory.buffer.byteLength, stack: top, used }
  })
}
`

export async function site(t, { browser, env = {}, web = () => new Response(null, { status: 503 }), patch = {} } = {}) {
  const calls = []
  const names = ['index', 'sandbox', 'post', 'widget']
  const sources = Object.fromEntries(names.map(name => [name + '.js', built(name + '.js').toString()]))
  sources['sandbox.js'] += inspect
  for (const [name, change] of Object.entries(patch)) sources[name] = change(sources[name])
  const mf = new Miniflare({
    cf: false,
    workers: [{
      config: {
        name: 'site',
        compatibilityDate: '2026-10-01',
        exports: { PublicPost: { type: 'durable-object', storage: 'sqlite' } },
        env: { ...env, POSTS: { type: 'durable-object', worker: 'site', exportName: 'PublicPost' } },
        manifest: {
          mainModule: 'test.js',
          modules: {
            'test.js': { type: 'esm', contents: main },
            ...Object.fromEntries(Object.entries(sources).map(([name, contents]) => [name, { type: 'esm', contents }])),
            'sharing.wasm': { type: 'wasm', contents: built('sharing.wasm') }
          }
        }
      },
      dev: { outboundService: { type: 'fetcher', handler: async request => {
        const url = new URL(request.url)
        if (url.host !== 'test.invalid') {
          calls.push(url.host + url.pathname)
          return web(url, request)
        }
        const body = await request.json()
        if (url.pathname === '/limit') return new Response()
        if (url.pathname === '/frame') return new Response(`${body.width} wide at ${body.time} of ${body.bytes} bytes`)
        calls.push(url.pathname === '/close' ? 'close' : body.engine)
        return url.pathname === '/close' ? new Response() : browser(body)
      } } }
    }]
  })
  t.after(() => mf.dispose())
  const send = async (url, options) => {
    const start = performance.now()
    const response = await mf.dispatchFetch(url, { redirect: 'manual', ...options })
    const body = Buffer.from(await response.arrayBuffer())
    return { status: response.status, headers: response.headers, body, ms: Math.round(performance.now() - start) }
  }
  return {
    calls,
    read: (path, headers = { 'User-Agent': 'WhatsApp/2' }, options) => send(new URL(path, 'https://sharing.sh'), { headers, ...options }),
    memory: async () => JSON.parse((await send('https://control.invalid/memory')).body),
    later: seconds => send('https://control.invalid/later?seconds=' + seconds),
    forget: () => send('https://control.invalid/forget'),
    kept: async () => JSON.parse((await send('https://control.invalid/kept')).body),
    cached: (cache, key) => send('https://control.invalid/?' + new URLSearchParams({ cache, key })),
    keep: (cache, key, body) => send('https://control.invalid/?' + new URLSearchParams({ cache, key }), { method: 'PUT', body })
  }
}
