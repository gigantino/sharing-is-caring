async function receive(request) {
  const data = await request.formData()
  for (const key of ['url', 'text', 'title']) {
    const text = data.get(key)
    if (typeof text !== 'string') continue
    const link = text.match(/(?:^|\s)(https?:\/\/[^\s<>]+)/i)?.[1]
    if (link && link.length <= 4096) {
      return Response.redirect(self.location.origin + '/#share=' + encodeURIComponent(link), 303)
    }
  }
  return Response.redirect(self.location.origin + '/#share=', 303)
}

self.addEventListener('fetch', event => {
  const { request } = event
  if (request.method !== 'POST' || request.mode !== 'navigate') return
  const url = new URL(request.url)
  if (url.origin === self.location.origin && url.pathname === '/receive') {
    event.respondWith(receive(request))
  }
})
