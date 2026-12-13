import { shorten } from './shorten.js'

export async function shareLink(raw, origin) {
  const url = raw.trim()
  const input = url.startsWith(origin + '/') ? url.slice(origin.length) : url
  const path = await shorten(input)
  if (!path) return
  // Only YouTube has a single-segment path. Discord needs to see the video
  // host in the posted URL, before it follows any sharing.sh redirects.
  const youtube = /^\/[A-Za-z0-9_-]{11}(?:\?t=\d+)?$/.test(path)
  return (youtube ? 'https://youtu.be' : origin) + path
}

// Agents can ask for a URL without changing the form or the clipboard.
export async function registerShareTool(context, origin) {
  if (!context?.registerTool) return
  await context.registerTool({
    name: 'create_share_link',
    description: 'Make a complete share link for a public X, Instagram, YouTube or Bluesky post. YouTube links use youtu.be so chat apps can select their own player. This checks the URL format without fetching the post.',
    annotations: { readOnlyHint: true },
    inputSchema: {
      type: 'object',
      properties: { url: { type: 'string', description: 'The original public post or video URL.' } },
      required: ['url'],
      additionalProperties: false
    },
    outputSchema: {
      type: 'object',
      properties: { url: { type: 'string', format: 'uri' } },
      required: ['url']
    },
    async execute({ url }) {
      const result = await shareLink(url, origin)
      if (!result) throw new Error('Unsupported post URL.')
      return { url: result }
    }
  })
}
