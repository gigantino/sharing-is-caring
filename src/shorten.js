export async function shorten(input) {
  const response = await fetch('/link', { method: 'POST', body: input })
  if (response.status === 400 || response.status === 413) return
  if (!response.ok) throw new Error('Link service unavailable')
  return response.text()
}

if ('serviceWorker' in navigator) {
  navigator.serviceWorker.register('/redirect.js', { type: 'module' }).catch(() => {})
}
