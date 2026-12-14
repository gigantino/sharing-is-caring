import init, { destination } from './pkg/links.js'

let ready
async function restore() {
  const response = await caches.match('/pkg/links_bg.wasm', { cacheName: 'sharing-parser' })
  if (!response) throw new Error('Parser evicted')
  await init({ module_or_path: response })
}

async function navigate(request, path) {
  try {
    await (ready ??= restore())
    const target = destination(path, self.navigator.userAgent)
    if (target) return Response.redirect(target, 307)
  } catch {
    // Storage may have been cleared or the parser replaced during an update.
    ready = undefined
  }
  return fetch(request)
}

self.addEventListener('fetch', event => {
  const { request } = event
  if (request.mode !== 'navigate' || request.method !== 'GET') return
  const url = new URL(request.url)
  if (url.origin !== self.location.origin || url.pathname === '/' || url.pathname.startsWith('/media/')) return
  event.respondWith(navigate(request, url.pathname + url.search))
})
