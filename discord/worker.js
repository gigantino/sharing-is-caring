import bot from '../build/discord/bot.wasm'

const api = 'https://sharing.sh/api/link'
const mostAnswered = 64 * 1024
const encoder = new TextEncoder()

async function isSigned({ headers }, body, publicKey) {
  try {
    const key = await crypto.subtle.importKey('raw', Uint8Array.fromHex(publicKey), 'Ed25519', false, ['verify'])
    const signature = Uint8Array.fromHex(headers.get('X-Signature-Ed25519'))
    return await crypto.subtle.verify('Ed25519', key, signature, encoder.encode(headers.get('X-Signature-Timestamp') + body))
  } catch {
    return false
  }
}

function start() {
  const wasm = new WebAssembly.Instance(bot).exports
  wasm.__wasm_call_ctors()
  const reserve = size => wasm.blood_alloc(size, 16) >>> 0
  const place = text => {
    const bytes = encoder.encode(text)
    const at = reserve(bytes.length || 1)
    new Uint8Array(wasm.memory.buffer, at).set(bytes)
    return [at, bytes.length]
  }
  return (name, ...inputs) => {
    const places = inputs.flatMap(place)
    const out = reserve(mostAnswered)
    const length = wasm[name](...places, out, mostAnswered)
    return new TextDecoder().decode(new Uint8Array(wasm.memory.buffer, out, length))
  }
}

async function ask(question) {
  try {
    const headers = { 'Content-Type': 'application/json' }
    const response = await fetch(api, { method: 'POST', headers, body: question, signal: AbortSignal.timeout(2000) })
    return await response.text()
  } catch {
    return ''
  }
}

export default {
  async fetch(request, env) {
    if (request.method !== 'POST') return new Response('Not found', { status: 404 })
    const body = await request.text()
    if (!await isSigned(request, body, env.DISCORD_PUBLIC_KEY)) return new Response('Bad signature', { status: 401 })
    const call = start()
    const question = call('question', body)
    const answer = call('answer', body, question && await ask(question))
    return answer ? new Response(answer, { headers: { 'Content-Type': 'application/json' } }) : new Response('Unknown command', { status: 400 })
  },
}
