import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { mkdtemp, readFile, rm } from 'node:fs/promises'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { extname, join } from 'node:path'
import { sleep } from './site.mjs'

const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.wasm': 'application/wasm', '.svg': 'image/svg+xml' }

export async function until(check) {
  const end = Date.now() + 8_000
  while (!await check().catch(() => false)) {
    if (Date.now() > end) throw Error('Never true: ' + check)
    await sleep(100)
  }
}

export async function host(t, assets) {
  const site = { assets, changed: {}, offline: false, asked: [] }
  const server = createServer(async (request, response) => {
    const { pathname } = new URL(request.url, 'http://localhost')
    if (site.offline) return request.socket.destroy()
    site.asked.push(pathname)
    const name = pathname === '/' ? 'index.html' : pathname.slice(1)
    const body = site.changed[name] ?? await readFile(join(site.assets, name)).catch(() => undefined)
    response.writeHead(body ? 200 : 404,
      { 'Content-Type': types[extname(name)] ?? 'text/plain', 'Cache-Control': 'no-cache' })
    response.end(body)
  }).listen(0, 'localhost')
  await once(server, 'listening')
  t.after(() => server.close())
  site.url = 'http://localhost:' + server.address().port
  return site
}

export async function browser(t) {
  const profile = await mkdtemp(join(tmpdir(), 'chrome-'))
  const chrome = spawn(process.env.CHROME ?? 'google-chrome-stable', [
    '--headless=new', '--no-sandbox', '--no-first-run', '--remote-debugging-port=0', '--user-data-dir=' + profile,
    '--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE localhost', 'about:blank'
  ], { stdio: ['ignore', 'ignore', 'pipe'] })
  t.after(async () => {
    chrome.kill('SIGKILL')
    await once(chrome, 'exit')
    await rm(profile, { recursive: true, maxRetries: 5 })
  })
  let log = ''
  while (!log.includes('/devtools/browser/')) log += (await once(chrome.stderr, 'data'))[0]
  const [, address] = log.match(/ws:\/\/([^/]+)\/devtools/)
  const tab = await (await fetch('http://' + address + '/json/new', { method: 'PUT' })).json()
  const socket = new WebSocket(tab.webSocketDebuggerUrl)
  await once(socket, 'open')
  let last = 0
  let visited
  socket.addEventListener('message', ({ data }) => {
    const { method, params } = JSON.parse(data)
    if (method === 'Fetch.requestPaused') send('Fetch.fulfillRequest', { requestId: params.requestId, responseCode: 200 })
    if (method !== 'Network.requestWillBeSent' || params.type !== 'Document') return
    visited = params.request.url + (params.request.urlFragment ?? '')
  })
  const send = (method, params = {}) => new Promise((resolve, reject) => {
    const id = ++last
    socket.addEventListener('message', function listen({ data }) {
      const { id: answered, result, error } = JSON.parse(data)
      if (answered !== id) return
      socket.removeEventListener('message', listen)
      if (error) reject(Error(error.message))
      else resolve(result)
    })
    socket.send(JSON.stringify({ id, method, params }))
  })
  await send('Network.enable')
  await send('Fetch.enable', { patterns: [{ urlPattern: 'https://*' }] })
  return {
    async run(code) {
      const { result, exceptionDetails } = await send('Runtime.evaluate',
        { expression: code, awaitPromise: true, returnByValue: true })
      if (exceptionDetails) throw Error(exceptionDetails.exception?.description ?? exceptionDetails.text)
      return result.value
    },
    async open(url) {
      await send('Page.navigate', { url })
      return visited
    }
  }
}
