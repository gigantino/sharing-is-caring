const everywhere = { integration_types: [1], contexts: [0, 1, 2] }
const link = { type: 3, name: 'link', description: 'The link to share', required: true }
const translate = { type: 3, name: 'translate', description: 'Show the preview in this language', autocomplete: true }

export const commands = [
  {
    ...everywhere,
    name: 'share',
    description: 'Post a short link with a rich preview',
    options: [link, { type: 3, name: 'note', description: 'Text above the link', max_length: 1000 }, translate],
  },
  {
    ...everywhere,
    name: 'short',
    description: 'Get a short link that only you can see',
    options: [link, translate],
  },
  { ...everywhere, type: 3, name: 'Fix links' },
]
