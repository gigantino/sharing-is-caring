import puppeteer from '@cloudflare/puppeteer'
import { video } from './video.js'
import { PostCache } from './posts.js'
import { remotePost } from './script.js'

const widget = 'https://platform.twitter.com/embed/Tweet.html?id='
const allowedDomains = ['platform.twitter.com', 'cdn.syndication.twimg.com', 'abs.twimg.com']

async function readPost(env, ctx, id, signal) {
  const browser = await puppeteer.launch(env.BROWSER, { guardrails: { allowedDomains } })
  try {
    signal.throwIfAborted()
    const page = await browser.newPage()
    const [response] = await Promise.all([
      page.waitForResponse(r => r.url().startsWith('https://cdn.syndication.twimg.com/tweet-result?'), { signal }),
      page.goto(widget + id, { waitUntil: 'domcontentloaded', signal }).then(navigation => {
        if (!navigation?.ok()) throw Error('Widget unavailable')
      })
    ])
    if (!response.ok()) return new Response(null, { status: 502 })
    const tweet = await response.json()
    if (tweet?.id_str !== id || tweet.user?.protected) return new Response(null, { status: 404 })
    return Response.json(tweet)
  } finally {
    ctx.waitUntil(browser.close())
  }
}

function response({ tweet, status }) {
  return tweet ? Response.json(tweet) : new Response(null, { status })
}

export class PublicPost extends PostCache {
  constructor(state, env) {
    super(state, id => remotePost(env, state, id, widget + id, allowedDomains))
  }

  async fetch(request) {
    const id = new URL(request.url).searchParams.get('id')
    return response(await this.read(id))
  }
}

export default {
  async fetch(request, env, ctx) {
    const url = new URL(request.url)
    if (url.pathname.startsWith('/media/x/')) return video(request, env, ctx)
    const id = url.searchParams.get('id')
    if (request.method !== 'GET' || !/^[1-9][0-9]{0,19}$/.test(id) || request.url !== widget + id) {
      return new Response(null, { status: 400 })
    }
    if (process.env.NODE_ENV !== 'development' && typeof env.BROWSER?.script === 'function') {
      if (env.POSTS) {
        try {
          return await env.POSTS.getByName(id).fetch(request)
        } catch {}
      }
      return response(await remotePost(env, ctx, id, request.url, allowedDomains))
    }
    const { success } = await env.LAUNCHES.limit({ key: 'widget' })
    if (!success) return new Response(null, { status: 429 })

    const signal = AbortSignal.timeout(5000)
    const result = readPost(env, ctx, id, signal).catch(() => new Response(null, { status: 502 }))
    ctx.waitUntil(result)
    return Promise.race([
      result,
      new Promise(resolve => signal.addEventListener('abort', () => resolve(new Response(null, { status: 504 }))))
    ])
  }
}
