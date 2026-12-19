import {
  BufferSource, BufferTarget, EncodedAudioPacketSource, EncodedPacketSink, EncodedVideoPacketSource,
  Input, MP4, Mp4OutputFormat, Output
} from 'mediabunny'

const cdn = 'https://video.twimg.com'
const pathPattern = /^\/media\/x\/(amplify_video|ext_tw_video)\/([1-9]\d{0,19})\/([\w-]{16})\.mp4$/
const maxBytes = 10 * 1024 * 1024
const active = new Map()

async function read(path, budget, signal) {
  const result = await fetch(cdn + path, { redirect: 'manual', signal })
  if (result.status !== 200 || !result.body) throw Error('Missing media')
  const parts = []
  for await (const part of result.body) {
    budget.remaining -= part.byteLength
    if (budget.remaining < 0) throw Error('Media too large')
    parts.push(part)
  }
  return parts
}

function join(parts) {
  const bytes = new Uint8Array(parts.reduce((n, p) => n + p.byteLength, 0))
  let offset = 0
  for (const part of parts) {
    bytes.set(part, offset)
    offset += part.byteLength
  }
  return bytes
}

async function playlist(root, path, signal) {
  if (!path?.startsWith(root + 'pl/') || !/^\/[\w/-]+\.m3u8$/.test(path)) throw Error('Invalid playlist')
  const text = new TextDecoder().decode(join(await read(path, { remaining: 32768 }, signal)))
  if (!text.startsWith('#EXTM3U') || /#EXT-X-(?:SESSION-KEY|KEY|BYTERANGE|DISCONTINUITY)/.test(text)) {
    throw Error('Unsupported playlist')
  }
  return text.trim().split(/\r?\n/)
}

async function track(root, path, kind, signal) {
  const lines = await playlist(root, path, signal)
  const init = lines.find(line => line.startsWith('#EXT-X-MAP:'))?.match(/^#EXT-X-MAP:URI="([^"]+)"$/)?.[1]
  const segments = lines.filter(line => line && !line.startsWith('#'))
  const prefix = root + kind + '/'
  if (lines.at(-1) !== '#EXT-X-ENDLIST' || !init?.startsWith(prefix) || !/^\/[\w/-]+\.mp4$/.test(init)
      || !segments.length || segments.length > 32
      || segments.some(p => !p.startsWith(prefix) || !/^\/[\w/-]+\.m4s$/.test(p))) {
    throw Error('Invalid segments')
  }
  const durations = lines.filter(l => l.startsWith('#EXTINF:')).map(l => parseFloat(l.slice(8)))
  const seconds = durations.reduce((sum, n) => sum + n, 0)
  if (durations.length !== segments.length || !(seconds > 0 && seconds <= 91)) throw Error('Invalid duration')
  return { paths: [init, ...segments], seconds }
}

async function rendition(root, key, signal) {
  const lines = await playlist(root, root + 'pl/' + key + '.m3u8', signal)
  const options = []
  for (const [i, line] of lines.entries()) {
    if (!line.startsWith('#EXT-X-STREAM-INF:') || !line.includes('avc1.')) continue
    const size = line.match(/RESOLUTION=(\d+)x(\d+)/)
    if (!size) continue
    const short = Math.min(+size[1], +size[2])
    const bandwidth = Number(line.match(/AVERAGE-BANDWIDTH=(\d+)/)?.[1])
    if (!bandwidth) continue
    const audio = line.match(/AUDIO="([^"]+)"/)?.[1]
    options.push({ bandwidth, width: +size[1], height: +size[2], score: short <= 720 ? short : -short, video: lines[i + 1], audio })
  }
  for (const best of options.sort((a, b) => b.score - a.score).slice(0, 4)) {
    const video = await track(root, best.video, 'vid/avc1', signal)
    if (video.seconds * best.bandwidth / 8 > maxBytes * 0.9) continue
    const lists = [video.paths]
    if (best.audio) {
      const line = lines.find(l => l.startsWith('#EXT-X-MEDIA:') && l.includes('GROUP-ID="' + best.audio + '"'))
      const audio = await track(root, line?.match(/URI="([^"]+)"/)?.[1], 'aud/mp4a', signal)
      lists.push(audio.paths)
    }
    return { width: best.width, height: best.height, lists }
  }
  throw Error('Missing video')
}

export async function playback({ track, posterImage }, signal) {
  if (track?.mediaAvailability?.status !== 'available' || track.isEventGeoblocked ||
      !(track.durationMs > 0 && track.durationMs <= 90000)) return
  const match = /^https:\/\/video\.twimg\.com\/(amplify_video|ext_tw_video)\/([1-9]\d{0,19})\/pl\/([\w-]{16})\.m3u8(?:\?(?:tag|v)=\d+)?$/.exec(track.playbackUrl)
  if (!match || match[2] !== track.contentId || !posterImage?.startsWith('https://pbs.twimg.com/')) return
  const root = '/' + match[1] + '/' + match[2] + '/'
  const best = await rendition(root, match[3], signal)
  return {
    media_url_https: posterImage, playback: '/media/x' + root + match[3] + '.mp4',
    original_info: { width: best.width, height: best.height }
  }
}

async function mux(buffers) {
  const output = new Output({ format: new Mp4OutputFormat({ fastStart: 'in-memory' }), target: new BufferTarget() })
  const jobs = []
  for (const [i, bytes] of buffers.entries()) {
    const input = new Input({ formats: [MP4], source: new BufferSource(bytes) })
    const track = await (i ? input.getPrimaryAudioTrack() : input.getPrimaryVideoTrack())
    const decoderConfig = await track.getDecoderConfig()
    const source = i ? new EncodedAudioPacketSource('aac') : new EncodedVideoPacketSource('avc')
    if (i) output.addAudioTrack(source)
    else output.addVideoTrack(source)
    jobs.push(async () => {
      for await (const packet of new EncodedPacketSink(track).packets()) {
        await source.add(packet, { decoderConfig })
      }
      source.close()
    })
  }
  await output.start()
  await Promise.all(jobs.map(job => job()))
  await output.finalize()
  return output.target.buffer
}

async function assemble([, kind, id, key]) {
  const controller = new AbortController()
  const timer = setTimeout(() => controller.abort(), 10000)
  try {
    const { lists } = await rendition('/' + kind + '/' + id + '/', key, controller.signal)
    const paths = lists.flat()
    const parts = []
    const budget = { remaining: maxBytes }
    let next = 0
    async function download() {
      while (next < paths.length) {
        const i = next++
        parts[i] = await read(paths[i], budget, controller.signal)
      }
    }
    await Promise.all(Array.from({ length: 5 }, download))
    return await mux(lists.map(list => join(parts.splice(0, list.length).flat())))
  } finally {
    controller.abort()
    clearTimeout(timer)
  }
}

function serve(data, request) {
  const size = data.byteLength
  const headers = {
    'Content-Type': 'video/mp4', 'Accept-Ranges': 'bytes', 'X-Content-Type-Options': 'nosniff',
    'Cache-Control': 'public, max-age=300', 'Content-Length': String(size)
  }
  if (request.method === 'HEAD') return new Response(null, { headers })
  const range = request.headers.get('Range')
  if (!range) return new Response(data, { headers })
  const match = /^bytes=(\d*)-(\d*)$/.exec(range)
  const start = match?.[1] ? Number(match[1]) : Math.max(0, size - Number(match?.[2]))
  const end = match?.[1] && match[2] ? Math.min(size - 1, Number(match[2])) : size - 1
  if (!(start <= end)) return new Response(null, { status: 416, headers: { 'Content-Range': 'bytes */' + size } })
  headers['Content-Range'] = 'bytes ' + start + '-' + end + '/' + size
  headers['Content-Length'] = String(end - start + 1)
  return new Response(new Uint8Array(data, start, end - start + 1), { status: 206, headers })
}

export async function video(request, env, ctx) {
  const url = new URL(request.url)
  const match = pathPattern.exec(url.pathname)
  if (!match || url.search || !['HEAD', 'GET'].includes(request.method)) return new Response(null, { status: 404 })
  try {
    const cache = await caches.open('x-mp4')
    const hit = await cache.match(request.url)
    if (hit) {
      if (request.method === 'HEAD') return new Response(null, { headers: hit.headers })
      if (!request.headers.has('Range')) return hit
      return serve(await hit.arrayBuffer(), request)
    }
    let result = active.get(url.pathname)
    if (!result) {
      if (active.size >= 3) return new Response(null, { status: 503 })
      const previous = Array.from(active.values()).at(-1)
      result = (async () => {
        if (!(await env.VIDEOS.limit({ key: 'mp4' })).success) return null
        if (previous) await previous.catch(() => {})
        const data = await assemble(match)
        ctx.waitUntil(cache.put(request.url, serve(data, new Request(request.url))).catch(() => {}))
        return data
      })().finally(() => active.delete(url.pathname))
      active.set(url.pathname, result)
      ctx.waitUntil(result.catch(() => {}))
    }
    const data = await result
    return data ? serve(data, request) : new Response(null, { status: 429 })
  } catch {
    return new Response(null, { status: 502 })
  }
}
