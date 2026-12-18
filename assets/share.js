import { shorten } from './shorten.js'

const prefix = /^\/(?!(?:gh|hf)\/)([a-z]{2}(?:,[a-z]{2})?)\/(?!status(?:es)?\/)/i

export function linkLanguages(raw, origin) {
  const url = raw.trim()
  if (!url.startsWith(origin + '/')) return []
  return url.slice(origin.length).match(prefix)?.[1].toLowerCase().split(',') ?? []
}

// This only chooses a form control. The shared Rust parser validates the URL.
export function repositoryInput(raw, origin) {
  let path = raw.trim()
  if (path.startsWith(origin + '/')) path = path.slice(origin.length)
  path = path.replace(prefix, '/').replace(/^\//, '')
  const port = /^http:\/\//i.test(path) ? /^([^/:]+):80\// : /^([^/:]+):443\//
  path = path.replace(/^https?:\/\//i, '').replace(port, '$1/')
  const [host, ...parts] = path.split(/[?#]/, 1)[0].split('/')
  let file
  if (/^(?:hf|(?:www\.)?(?:huggingface|hf)\.co)$/i.test(host)) {
    // Hub hosts ignore case. Reserved routes, owner names and actions don't.
    const [kind] = parts
    if (kind === 'posts' || kind === 'blog') return
    const action = kind === 'datasets' || kind === 'spaces' ? 3 : 2
    file = parts[action] === 'blob' && !!parts[action + 1] && !!parts[action + 2]
  } else {
    if (!/^(?:gh|gist|(?:www\.|gist\.)?github\.com|raw\.githubusercontent\.com)$/i.test(host)) return
    file = /^(?:raw\.githubusercontent\.com\/|(?:gh|(?:www\.)?github\.com)\/[^/]+\/[^/]+\/(?:b|blob|raw)\/)/i.test(path)
  }
  const [, from, to] = path.match(/[?#&]L(\d+)(?:C\d+)?(?:-L(\d+)(?:C\d+)?)?(?:&|$)/) ?? []
  return { file, from, to }
}

// A language picked before the URL belongs to the first paste or uninterrupted
// typing. Replacing the URL takes its own prefix, never the previous selection.
export function previewInput(raw, origin, pending, inputType) {
  const text = raw.trim()
  const repository = repositoryInput(text, origin)
  const typing = inputType === 'insertText'
  const first = pending && !text.startsWith(origin + '/') &&
    (!pending.text || (typing && text.startsWith(pending.text)))
  // While typing, hf.co/b can still become a blog URL.
  const next = first && typing ? { text, languages: pending.languages } : undefined
  const languages = first ? pending.languages : linkLanguages(text, origin)
  return { repository, languages: repository ? [] : languages, pending: next }
}

export function selectLines(raw, origin, from, to) {
  const base = raw.trim().split('#')[0].replace(/([?&])L\d+(?:C\d+)?(?:-L\d+(?:C\d+)?)?(&|$)/, (_, sep, more) => more && sep)
  if (!from) return base
  const sep = base.startsWith(origin + '/') || base.startsWith('/') ? (base.includes('?') ? '&' : '?') : '#'
  return base + sep + 'L' + from + (to && to !== from ? '-L' + to : '')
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
    description: 'Make a share link for a public post, GitHub or Hugging Face URL, Claude Artifact or shared ChatGPT page. This checks the URL format without fetching the post.',
    annotations: { readOnlyHint: true },
    inputSchema: {
      type: 'object',
      properties: {
        url: { type: 'string', description: 'The public URL. Keep file line ranges such as #L21-L23 and comment anchors.' },
        languages: {
          type: 'array', uniqueItems: true, maxItems: 2,
          items: { type: 'string', pattern: '^[a-z]{2}$' },
          description: 'Optional preview languages in display order, e.g. ["sv","es"]. Use [] for the original. Omit languages for GitHub and Hugging Face repository URLs, which use the original.'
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
