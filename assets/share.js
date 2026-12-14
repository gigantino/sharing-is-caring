import { shorten } from './shorten.js'

const prefix = /^\/([a-z]{2}(?:,[a-z]{2})?)\/(?!status(?:es)?\/)/i

export function linkLanguages(raw, origin) {
  const url = raw.trim()
  if (!url.startsWith(origin + '/')) return []
  return url.slice(origin.length).match(prefix)?.[1].toLowerCase().split(',') ?? []
}

export async function shareLink(raw, origin, languages) {
  const url = raw.trim()
  let input = url.startsWith(origin + '/') ? url.slice(origin.length) : url
  if (input.startsWith('//')) return
  let selected = ''
  if (languages !== undefined) {
    if (!Array.isArray(languages) || languages.length > 2 ||
        languages.some(code => typeof code !== 'string' || !/^[a-z]{2}$/.test(code))) return
    input = input.replace(prefix, '/')
    if (languages.length) {
      selected = '/' + languages.join(',') + '/'
      input = selected + input.replace(/^\//, '')
    }
  }
  const path = await shorten(input)
  if (path?.startsWith(selected)) return origin + path
}

// Agents can ask for a URL without changing the form or the clipboard.
export async function registerShareTool(context, origin) {
  if (!context?.registerTool) return
  await context.registerTool({
    name: 'create_share_link',
    description: 'Make a share link for a public post, Claude Artifact, ChatGPT chat, shared Canvas or published ChatGPT Site. This checks the URL format without fetching the post.',
    annotations: { readOnlyHint: true },
    inputSchema: {
      type: 'object',
      properties: {
        url: { type: 'string', description: 'The public post, video, chat, artifact or Site URL.' },
        languages: {
          type: 'array', uniqueItems: true, maxItems: 2,
          items: { type: 'string', pattern: '^[a-z]{2}$' },
          description: 'Optional preview languages in display order, e.g. ["sv","es"]. Use [] for the original.'
        }
      },
      required: ['url'],
      additionalProperties: false
    },
    outputSchema: {
      type: 'object',
      properties: { url: { type: 'string', format: 'uri' } },
      required: ['url']
    },
    async execute({ url, languages }) {
      const result = await shareLink(url, origin, languages)
      if (!result) throw new Error('Unsupported post URL.')
      return { url: result }
    }
  })
}
