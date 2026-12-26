import { spawnSync } from 'node:child_process'
import { mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { commands } from './commands.js'

const { DISCORD_TOKEN: token, ...env } = process.env
if (!token) throw new Error('Set DISCORD_TOKEN to the bot token.')

async function discord(method, path, body) {
  const response = await fetch('https://discord.com/api/v10' + path, {
    method,
    headers: {
      Authorization: 'Bot ' + token.trim(),
      'Content-Type': 'application/json',
      'User-Agent': 'DiscordBot (https://sharing.sh, 1.0)',
    },
    body: body && JSON.stringify(body),
  })
  if (!response.ok) throw new Error(`${method} ${path} answered ${response.status}: ${await response.text()}`)
  return response.json()
}

function run(command, args, variables) {
  const { status } = spawnSync(command, args, { stdio: 'inherit', env: { ...env, ...variables } })
  if (status !== 0) throw new Error(`${command} failed.`)
}

function deploy(app) {
  const folder = mkdtempSync(join(tmpdir(), 'sharing-discord-'))
  const output = join(folder, 'deploy.jsonl')
  try {
    run('sh', [join(import.meta.dirname, 'build.sh')])
    run('npx', [
      'wrangler', 'deploy', '-c', join(import.meta.dirname, 'wrangler.toml'),
      '--var', 'DISCORD_PUBLIC_KEY:' + app.verify_key,
    ], { WRANGLER_OUTPUT_FILE_PATH: output })
    const events = readFileSync(output, 'utf8').trim().split('\n').map(line => JSON.parse(line))
    return events.find(event => event.type === 'deploy').targets[0]
  } finally {
    rmSync(folder, { recursive: true })
  }
}

async function connect(url) {
  const settings = {
    interactions_endpoint_url: url,
    integration_types_config: { 1: { oauth2_install_params: { scopes: ['applications.commands'], permissions: '0' } } },
  }
  for (let attempt = 1; ; attempt++) {
    try {
      return await discord('PATCH', '/applications/@me', settings)
    } catch (error) {
      if (attempt === 5) throw error
      await new Promise(resolve => setTimeout(resolve, 5000))
    }
  }
}

const app = await discord('GET', '/applications/@me')
await connect(deploy(app))
await discord('PUT', `/applications/${app.id}/commands`, commands)
console.log(`Add it to your account: https://discord.com/oauth2/authorize?client_id=${app.id}&integration_type=1&scope=applications.commands`)
