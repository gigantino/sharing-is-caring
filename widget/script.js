async function load({ send, on }, url, hosts) {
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
    on('Network.responseReceived', ({ requestId, response }) => {
      const data = response.url.startsWith('https://cdn.syndication.twimg.com/tweet-result?')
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
  })
  const [result] = await Promise.all([post, navigation])
  return result
}

async function attempt(env, ctx, code, id, stateless) {
  const limiter = stateless ? env.STATELESS : env.LAUNCHES
  if (!(await limiter.limit({ key: 'widget' })).success) throw Error('Busy')
  const options = stateless ? { browser: 'kitesurf', timeout: 3500 } : { keepAlive: 10000, timeout: 4300 }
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
  const tweet = JSON.parse(body)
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

async function lookup(env, ctx, id, code) {
  const primary = attempt(env, ctx, code, id, false)
  ctx.waitUntil(primary.catch(() => {}))
  let timer
  const slow = new Promise(resolve => { timer = setTimeout(resolve, 1300) })
  const first = await Promise.race([primary.catch(() => null), slow])
  clearTimeout(timer)
  if (first) return first
  const backup = attempt(env, ctx, code, id, true)
  ctx.waitUntil(backup.catch(() => {}))
  return Promise.any([primary, backup]).catch(() => ({ status: 502 }))
}

export async function remotePost(env, ctx, id, url, hosts) {
  let result = pending.get(id)
  if (!result) {
    const code = `client => (${load})(client, ${JSON.stringify(url)}, ${JSON.stringify(hosts)})`
    let timer
    const deadline = new Promise(resolve => { timer = setTimeout(() => resolve({ status: 504 }), 5000) })
    result = Promise.race([lookup(env, ctx, id, code), deadline]).finally(() => {
      clearTimeout(timer)
      pending.delete(id)
    })
    pending.set(id, result)
    ctx.waitUntil(result)
  }
  const { tweet, status } = await result
  return tweet ? Response.json(tweet) : new Response(null, { status })
}
