import { isFull, open, run } from './sandbox.js'

export { PublicPost } from './post.js'

const MOST_SENT = 256 * 1024
const MOST_WATCHED = 4 * 1000 * 1000
const unavailable = () => new Response('Unavailable.', { status: 503, headers: { 'Cache-Control': 'no-store' } })

async function sent({ body }) {
  const late = new Promise((_, reject) => setTimeout(reject, 5000, Error('Unfinished')))
  const parts = []
  const reader = body?.getReader()
  for (let size = 0; reader && size < MOST_SENT;) {
    const { done, value } = await Promise.race([reader.read(), late])
    if (done) break
    parts.push(value)
    size += value.length
  }
  return new Blob(parts).text()
}

async function drawn(answer, env, request, ctx) {
  const [second, video] = answer.headers.get('Still').split(' ')
  try {
    const clip = await fetch(video, { headers: { Range: 'bytes=0-' + (MOST_WATCHED - 1) }, signal: AbortSignal.timeout(5000) })
    if (!clip.ok) return answer
    const frame = await env.MEDIA.input(clip.body).transform({ width: 960 }).output({ mode: 'frame', time: second + 's', format: 'jpg' }).response()
    if (!frame.ok) return answer
    const headers = { 'Content-Type': 'image/jpeg', 'X-Content-Type-Options': 'nosniff', 'Cache-Control': 'public, max-age=86400' }
    const picture = new Response(await frame.arrayBuffer(), { headers })
    const cache = await caches.open('stills')
    ctx.waitUntil(cache.put(request.url, picture.clone()))
    return picture
  } catch {
    return answer
  }
}

export default {
  async fetch(request, env, ctx) {
    const { origin, pathname, search } = new URL(request.url)
    const header = name => request.headers.get(name) ?? ''
    const visit = [request.method, origin, pathname + search, header('User-Agent'), header('Accept'), header('Content-Type')]
    const job = {
      request,
      version: env.VERSION?.id,
      waitUntil: task => ctx.waitUntil(task),
      post: (id, signal) => {
        const ask = async () => env.POSTS.getByName(id).fetch('https://post/' + id, { signal })
        return ask().catch(ask)
      }
    }
    try {
      const still = pathname.startsWith('/media/x/') && await caches.open('stills').then(cache => cache.match(request.url))
      if (still) return still
      if (request.method === 'POST') visit.push(await sent(request))
      const input = visit.join('\n')
      const link = () => open(input, job).call('edge_fallback')
      const sandbox = open(input, job)
      const redirect = sandbox.call('edge_redirect')
      if (redirect) return redirect
      if (isFull()) return sandbox.call('edge_fallback')
      const answer = await run('edge_answer', sandbox).catch(link)
      return answer.headers.has('Still') ? drawn(answer, env, request, ctx) : answer
    } catch {
      return unavailable()
    }
  }
}
