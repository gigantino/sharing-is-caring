import packed from './parser.wasm.js'

const encoder = new TextEncoder()
const decoder = new TextDecoder()
const answer = 16384

async function start() {
  const bytes = Uint8Array.from(atob(packed), letter => letter.charCodeAt(0))
  const unpacked = new Blob([bytes]).stream().pipeThrough(new DecompressionStream('gzip'))
  const { instance } = await WebAssembly.instantiate(await new Response(unpacked).arrayBuffer())
  instance.exports.__wasm_call_ctors()
  return instance.exports
}

const parser = start()

async function call(name, ...parts) {
  const wasm = await parser
  const input = parts.join('\n')
  const size = input.length * 3 + answer
  const start = wasm.blood_alloc(size, 16) >>> 0
  const { written } = encoder.encodeInto(input, new Uint8Array(wasm.memory.buffer, start, size))
  const length = wasm[name](start, written, start + written, answer)
  const result = decoder.decode(new Uint8Array(wasm.memory.buffer, start + written, length))
  wasm.blood_free(start, size)
  return result
}

export const destination = (path, agent) => call('destination', agent, path)
export const received = form => call('received', form)

export async function read(text, site = '', languages = '', lines = '') {
  const [path, ask, kind, own, from, to] = (await call('field', site, languages, lines, text)).split('\n')
  return { path, ask, kind, languages: own, from, to }
}

export async function shorten(text, site = '', languages) {
  const { path, ask } = await read(text, site, languages).catch(() => ({ ask: text.replace(site + '/', '/') }))
  if (path || !ask) return path
  const response = await fetch(site + '/link', { method: 'POST', body: ask })
  if (response.ok) return response.text()
  if (response.status >= 500) throw Error('Link service unavailable')
}
