import { open, run } from './sandbox.js'
import { load } from './widget.js'

const hosts = ['platform.twitter.com', 'cdn.syndication.twimg.com', 'abs.twimg.com']
const denied = '{"__typename":"TweetTombstone"}'
const after = ms => new Promise(resolve => setTimeout(resolve, ms))
const within = (ms, task) => Promise.race([task, after(ms)]).catch(() => {})

export class PublicPost {
  constructor(ctx, env) {
    Object.assign(this, { ctx, env, version: 'post-' + env.VERSION?.id })
  }

  alarm() {
    return this.ctx.storage.deleteAll()
  }

  async fetch(request) {
    const saved = await this.ctx.storage.get(this.version)
    if (!(saved?.until > Date.now())) {
      this.pending ??= this.refresh(new URL(request.url).pathname.slice(1)).finally(() => { this.pending = undefined })
      this.ctx.waitUntil(this.pending.catch(() => {}))
    }
    const found = saved ?? await this.pending.catch(() => {})
    return new Response(found?.entry, { status: found ? 200 : 502 })
  }

  async refresh(id) {
    const { entry, until, forget, lasting } = await this.find(id)
    if (lasting) {
      await this.ctx.storage.setAlarm(forget)
      await this.ctx.storage.put(this.version, { entry, until })
    }
    return { entry }
  }

  async find(id) {
    const first = this.widget(id)
    const early = await within(1300, first)
    if (early) return early
    const pages = this.read(id)
    pages.catch(() => {})
    return await within(2950, Promise.any([first, this.widget(id, true)])) ?? pages
  }

  async read(id, tweet = '') {
    const response = await run('edge_post', open(id + '\n' + tweet, this.ctx))
    if (response.status !== 200) throw Error('Post unavailable')
    const [until, forget] = ['Until', 'Forget'].map(name => 1000 * response.headers.get(name))
    return { entry: await response.arrayBuffer(), until, forget }
  }

  async widget(id, stateless = false) {
    const { ctx, env } = this
    const limiter = stateless ? env.STATELESS : env.LAUNCHES
    if (!(await limiter.limit({ key: 'widget' })).success) throw Error('Busy')
    const url = 'https://platform.twitter.com/embed/Tweet.html?id=' + id
    const response = await env.BROWSER.script(
      `client => (${load})(client, ${JSON.stringify(url)}, ${JSON.stringify(hosts)})`,
      stateless ? { browser: 'kitesurf', timeout: 3500 } : { keepAlive: 10000, timeout: 4300 })
    const session = response.headers.get('cf-browser-session-id')
    if (session) ctx.waitUntil(env.BROWSER.closeSession(session))
    if (!response.ok) throw Error('Browser unavailable')
    const { status, body, base64Encoded } = (await response.json()).result ?? {}
    const gone = status === 404 || status === 410
    if (!gone && status >= 400 && status < 500) return this.read(id)
    if (!gone && !body) throw Error('Post unavailable')
    const tweet = base64Encoded ? new TextDecoder().decode(Uint8Array.from(atob(body), c => c.charCodeAt(0))) : body
    return { ...await this.read(id, gone ? denied : tweet), lasting: true }
  }
}
