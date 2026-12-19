import { recover, remember, restoreVideo } from './recovery.js'

async function load({ send, on }, url, hosts, video) {
  await send('Network.enable')
  await send('Fetch.enable', { patterns: [{ urlPattern: '*' }] })
  const post = new Promise((resolve, reject) => {
    let page, source
    on('Fetch.requestPaused', ({ requestId, request }) => {
      const target = new URL(request.url)
      const allowed = target.protocol === 'https:' && hosts.includes(target.host)
      const action = allowed
        ? send('Fetch.continueRequest', { requestId })
        : send('Fetch.failRequest', { requestId, errorReason: 'BlockedByClient' })
      action.catch(reject)
    })
    on('Network.requestWillBeSent', ({ requestId, request }) => {
      if (request.url === url) page = requestId
    })
    on('Network.responseReceived', ({ requestId, response, type }) => {
      if (type === 'Preflight') return
      const target = new URL(response.url)
      const data = video
        ? ['https://api.twitter.com', 'https://api.x.com'].includes(target.origin)
          && target.pathname === '/1.1/videos/tweet/config/' + video + '.json'
        : response.url.startsWith('https://cdn.syndication.twimg.com/tweet-result?')
      if ((requestId === page || data) && response.status >= 400) {
        resolve({ status: response.status })
      } else if (data && response.status === 200) {
        source = requestId
      }
    })
    on('Network.loadingFinished', ({ requestId }) => {
      if (requestId === source) send('Network.getResponseBody', { requestId }).then(resolve, reject)
    })
    on('Network.loadingFailed', ({ requestId }) => {
      if (requestId === page || requestId === source) reject(Error('Widget load failed'))
    })
  })
  const navigation = send('Page.navigate', { url }).then(result => {
    if (result.errorText) throw Error('Widget unavailable')
    return post
  })
  return Promise.race([post, navigation])
}

async function run(env, ctx, code, limiter, options) {
  if (!(await limiter.limit({ key: 'widget' })).success) throw Error('Busy')
  const response = await env.BROWSER.script(code, options)
  const session = response.headers.get('cf-browser-session-id')
  if (session) ctx.waitUntil(env.BROWSER.closeSession(session))
  if (!response.ok) throw Error('Browser unavailable')
  const { result } = await response.json()
  if (result?.status >= 400 && result.status < 500) return { status: result.status }
  if (!result?.body) throw Error('Missing post')
  const body = result.base64Encoded
    ? new TextDecoder().decode(Uint8Array.from(atob(result.body), c => c.charCodeAt(0)))
    : result.body
  return { data: JSON.parse(body) }
}

async function player(env, ctx, id) {
  const url = 'https://x.com/i/videos/tweet/' + id
  const hosts = ['x.com', 'api.x.com', 'api.twitter.com', 'abs.twimg.com', 'video.twimg.com', 'pbs.twimg.com']
  const code = `client => (${load})(client, ${JSON.stringify(url)}, ${JSON.stringify(hosts)}, "${id}")`
  const { data } = await run(env, ctx, code, env.PLAYERS, { keepAlive: 10000, timeout: 3200 })
  return data
}

async function attempt(env, ctx, code, id, stateless) {
  const limiter = stateless ? env.STATELESS : env.LAUNCHES
  const options = stateless ? { browser: 'kitesurf', timeout: 3500 } : { keepAlive: 10000, timeout: 4300 }
  const { data: tweet, status } = await run(env, ctx, code, limiter, options)
  if (status) return { status }
  if (tweet?.__typename === 'TweetTombstone' || tweet?.user?.protected) return { status: 404 }
  if (tweet?.id_str !== id) throw Error('Unexpected post')
  const handle = tweet.user?.screen_name
  if (typeof handle !== 'string' || !/^\w{1,15}$/.test(handle) || handle.toLowerCase() === 'i') {
    throw Error('Invalid author')
  }
  if (!tweet.text?.trim() && !tweet.note_tweet?.text?.trim() && !tweet.mediaDetails?.length &&
      !tweet.quoted_tweet && !tweet.retweeted_status && !tweet.retweeted_tweet && !tweet.card) {
    throw Error('Empty post')
  }
  return { tweet }
}

const pending = new Map()

async function within(promise, ms) {
  let timer
  const slow = new Promise(resolve => { timer = setTimeout(resolve, ms) })
  try {
    return await Promise.race([promise, slow])
  } finally {
    clearTimeout(timer)
  }
}

async function lookup(env, ctx, id, code, signal, progress) {
  const primary = attempt(env, ctx, code, id, false)
  const ready = primary.catch(() => null)
  ctx.waitUntil(ready)
  const first = within(ready, 1300)
  const quick = await within(ready, 400)
  if (quick) return quick
  const recovery = recover(id, signal, async post => {
    if (!await first && !signal.aborted) return player(env, ctx, post)
  }, progress).catch(() => null)
  ctx.waitUntil(recovery)
  const winner = await first
  if (winner) return winner
  const backup = attempt(env, ctx, code, id, true)
  ctx.waitUntil(backup.catch(() => {}))
  const result = await Promise.any([primary, backup]).catch(() => null)
  if (result) return result
  const tweet = await recovery
  return tweet ? { tweet } : { status: 502 }
}

export async function remotePost(env, ctx, id, url, hosts) {
  let result = pending.get(id)
  if (!result) {
    const code = `client => (${load})(client, ${JSON.stringify(url)}, ${JSON.stringify(hosts)})`
    const controller = new AbortController()
    let timer, partial
    const deadline = new Promise(resolve => {
      timer = setTimeout(() => resolve(partial ? { tweet: partial } : { status: 504 }), 4650)
    })
    const fresh = lookup(env, ctx, id, code, controller.signal, tweet => { partial = tweet })
    result = Promise.race([fresh, deadline]).then(response => {
      const tweet = response.tweet
      if (tweet?.mediaDetails || tweet?.quoted_tweet?.mediaDetails) {
        if (partial && tweet !== partial) {
          restoreVideo(tweet, partial)
          restoreVideo(tweet.quoted_tweet, partial.quoted_tweet)
        }
        ctx.waitUntil(remember(tweet).catch(() => {}))
      }
      return response
    }).finally(() => {
      controller.abort()
      clearTimeout(timer)
      pending.delete(id)
    })
    pending.set(id, result)
    ctx.waitUntil(result)
  }
  const { tweet, status } = await result
  return tweet ? Response.json(tweet) : new Response(null, { status })
}
