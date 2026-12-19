import { playback } from './video.js'

const headers = { 'User-Agent': 'SharingIsCaring/0.1 (+https://sharing.sh; link preview)' }
const shortLink = /^https:\/\/t\.co\/[a-zA-Z0-9]{1,32}$/
const cacheKey = id => 'https://x.com/i/status/' + id

function usable(item) {
  if (!item?.media_url_https?.startsWith('https://pbs.twimg.com/')) return false
  if (item.playback || (!item.video_info && !['video', 'animated_gif'].includes(item.type))) return true
  return item.video_info?.variants?.some(v =>
    v.content_type === 'video/mp4' && v.url?.startsWith('https://video.twimg.com/'))
}

export function restoreVideo(post, recovered) {
  const handle = post?.user?.screen_name
  if (!Array.isArray(post?.mediaDetails) || !recovered?.mediaDetails || post.user?.protected ||
      post.id_str !== recovered.id_str || typeof handle !== 'string' ||
      handle.toLowerCase() !== recovered.user.screen_name.toLowerCase()) return
  for (const [index, item] of post.mediaDetails.entries()) {
    const source = recovered.mediaDetails[index]
    if (!source || item?.url !== source.url || !shortLink.test(source.url) || usable(item) ||
        !usable(source) || (!source.playback && !source.video_info)) continue
    if (source.playback) item.playback = source.playback
    else item.video_info = source.video_info
    if (recovered.fromCache) post.fromCache = true
  }
}

export async function remember(tweet) {
  const cache = await caches.open('x-attachments')
  for (const post of [tweet, tweet.quoted_tweet]) {
    const media = post?.mediaDetails
    if (!Array.isArray(media) || !media.length || media.length > 4 || post.user?.protected || post.fromCache ||
        !/^[1-9]\d{0,19}$/.test(post.id_str) || !shortLink.test(media[0]?.url)) continue
    if (!media.every(usable) || (tweet.recovered && !media[0].playback)) continue
    const body = JSON.stringify({ handle: post.user?.screen_name, media })
    if (body.length <= 32768) {
      await cache.put(cacheKey(post.id_str), new Response(body, { headers: { 'Cache-Control': 'max-age=1800' } }))
    }
  }
}

async function remembered(id, handle, link) {
  const cache = await caches.open('x-attachments')
  const hit = await cache.match(cacheKey(id))
  const entry = await hit?.json()
  if (entry?.handle === handle && entry.media[0]?.url === link) return entry.media
}

async function embed(id, signal) {
  const response = await fetch('https://publish.x.com/oembed?url=' + cacheKey(id) + '&omit_script=1',
    { headers, redirect: 'manual', signal })
  if (response.status !== 200) return
  const { url, html, author_name } = await response.json()
  const canonical = /^https:\/\/x\.com\/(\w{1,15})\/status\/(\d+)$/.exec(url)
  if (canonical?.[2] !== id || canonical[1].toLowerCase() === 'i' || typeof html !== 'string') return
  const paragraph = html.match(/<p\b([^>]*)>([\s\S]*?)<\/p>/)
  if (!paragraph) return
  const last = paragraph[2].trimEnd().match(/<a href="(https:\/\/t\.co\/[a-zA-Z0-9]{1,32})">([^<]+)<\/a>$/)
  const text = paragraph[2].replace(/<br\s*\/?>/g, '\n')
    .replace(/<a href="(https:\/\/t\.co\/\w+)">[^<]*<\/a>/g, '$1').replace(/<[^>]*>/g, '').trim()
  if (!text) return
  const tweet = {
    id_str: id, user: { screen_name: canonical[1], name: author_name }, text,
    lang: paragraph[1].match(/\blang="([a-z]{2})"/)?.[1]
  }
  return { tweet, link: last?.[1], picture: /^pic\.(twitter|x)\.com\/\w+$/.test(last?.[2]) }
}

async function resolve(link, signal) {
  const response = await fetch(link, { headers, redirect: 'manual', signal })
  await response.body?.cancel()
  if (![301, 302, 307, 308].includes(response.status)) return
  return /^https:\/\/(?:twitter|x)\.com\/(\w{1,15})\/status\/([1-9]\d{0,19})(?:\/(photo|video)\/1)?$/
    .exec(response.headers.get('Location'))
}

export async function recover(id, signal, player, progress) {
  let post = await embed(id, signal)
  if (!post) return
  const root = post.tweet
  root.recovered = true
  progress(root)
  try {
    if (post.link && !post.picture) {
      const target = await resolve(post.link, signal)
      if (!target || target[2] === id || target[3]) return root
      const quote = await embed(target[2], signal)
      if (quote?.tweet.user.screen_name.toLowerCase() !== target[1].toLowerCase()) return root
      root.text = root.text.slice(0, -post.link.length).trim()
      root.quoted_tweet = quote.tweet
      post = quote
    }
    const { tweet, link, picture } = post
    if (!picture) return root
    const handle = tweet.user.screen_name
    const media = await remembered(tweet.id_str, handle, link).catch(() => null)
    if (media) {
      tweet.mediaDetails = media
      tweet.fromCache = true
      return root
    }
    const target = await resolve(link, signal)
    if (target?.[2] !== tweet.id_str || target[1].toLowerCase() !== handle.toLowerCase() || !target[3]) return root
    const item = { url: link, media_url_https: 'https://jf.x.com/images/media-preview/' + tweet.id_str }
    tweet.mediaDetails = [item]
    if (target[3] === 'video' && !signal.aborted) {
      const data = await player(tweet.id_str)
      if (data && !signal.aborted) Object.assign(item, await playback(data, signal))
    }
  } catch {
    return root
  }
  return root
}
