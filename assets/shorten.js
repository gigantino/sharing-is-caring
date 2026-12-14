const canInstall = typeof window !== 'undefined' && 'serviceWorker' in navigator && 'caches' in window
const wasm = new URL('./pkg/links_bg.wasm', import.meta.url)
let parser

async function load() {
  const [module, response] = await Promise.all([import('./pkg/links.js'), fetch(wasm)])
  const copy = canInstall && response.clone()
  await module.default({ module_or_path: response })
  if (copy) prepareRedirects(copy).catch(() => {})
  return module.shorten
}

// Cache the parser only. No pasted links, posts or browsing history.
async function prepareRedirects(response) {
  const cache = await caches.open('sharing-parser')
  await cache.put(wasm, response)
  await navigator.serviceWorker.register('/redirect.js', { type: 'module' })
}

function getParser() {
  parser ??= load().catch(error => {
    parser = undefined
    throw error
  })
  return parser
}

export async function shorten(input) {
  return (await getParser())(input)
}

if (canInstall && !navigator.connection?.saveData) getParser().catch(() => {})
