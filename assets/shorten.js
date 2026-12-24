const canInstall = typeof window !== 'undefined' && 'serviceWorker' in navigator && 'caches' in window
const wasm = new URL('./pkg/links_bg.wasm?v=5', import.meta.url)
let parser

async function load() {
  const [module, response] = await Promise.all([import('./pkg/links.js'), fetch(wasm)])
  const copy = canInstall && response.clone()
  await module.default({ module_or_path: response })
  if (copy) prepareRedirects(copy).catch(() => {})
  return module
}

async function prepareRedirects(response) {
  const cache = await caches.open('sharing-parser')
  await cache.put(wasm, response)
}

function getParser() {
  parser ??= load().catch(error => {
    parser = undefined
    throw error
  })
  return parser
}

export async function shorten(input) {
  const module = await getParser()
  const path = module.shorten(input)
  if (path) return path
  const body = module.resolve_input(input)
  if (!body) return
  const response = await fetch('/link', { method: 'POST', headers: { 'Content-Type': 'text/plain' }, body })
  if (response.status === 400 || response.status === 413) return
  if (!response.ok) throw new Error('Link service unavailable')
  return response.text()
}

if (canInstall) {
  navigator.serviceWorker.register('/redirect.js', { type: 'module' }).catch(() => {})
  if (!navigator.connection?.saveData) getParser().catch(() => {})
}
