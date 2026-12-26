import { isFull, open, run } from './sandbox.js'

export { PublicPost } from './post.js'

const MOST_SENT = 256 * 1024
const MOST_WATCHED = 16 * 1000 * 1000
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

async function isFromDiscord({ headers }, body, { DISCORD_PUBLIC_KEY }) {
  const [key, signature] = [DISCORD_PUBLIC_KEY, headers.get('X-Signature-Ed25519') ?? ''].map(hex => Uint8Array.fromHex(hex))
  const signer = await crypto.subtle.importKey('raw', key, 'Ed25519', false, ['verify'])
  return crypto.subtle.verify('Ed25519', signer, signature, new TextEncoder().encode(headers.get('X-Signature-Timestamp') + body))
}

async function film({ MEDIA }, video, width, from, centiseconds, frames) {
  const clip = await fetch(video, { headers: { Range: 'bytes=0-' + (MOST_WATCHED - 1) }, signal: AbortSignal.timeout(5000) })
  if (!clip.ok) return clip
  const shot = frames
    ? { mode: 'spritesheet', time: '0s', duration: centiseconds / 100 + 's', imageCount: frames }
    : { mode: 'frame', time: from + 's', format: 'jpg' }
  return MEDIA.input(clip.body).transform({ width }).output(shot).response()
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
      film: (...scene) => film(env, ...scene),
      post: (id, signal) => {
        const ask = async () => env.POSTS.getByName(id).fetch('https://post/' + id, { signal })
        return ask().catch(ask)
      }
    }
    try {
      if (request.method === 'POST') visit.push(await sent(request))
      const input = visit.join('\n')
      if (request.method === 'POST' && pathname === '/discord') {
        const isSigned = await isFromDiscord(request, visit.at(-1), env).catch(() => false)
        if (!isSigned) return new Response('Bad signature.', { status: 401 })
        return isFull() ? unavailable() : await run('edge_command', open(input, job))
      }
      const link = () => open(input, job).call('edge_fallback')
      const sandbox = open(input, job)
      const redirect = sandbox.call('edge_redirect')
      if (redirect) return redirect
      if (isFull()) return sandbox.call('edge_fallback')
      return await run('edge_answer', sandbox).catch(link)
    } catch {
      return unavailable()
    }
  }
}
