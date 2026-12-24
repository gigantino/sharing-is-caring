import { cases, go, meta } from '../cases.mjs'

const slug = 'AbcdEfghIjklMnopQrst12'
const chat = 'cx_0123456789abcdef0123456789abcdef'
const canvas = 'abcde0123456789fabcde0123456789f'
const image = 'https://test.frame.claudeusercontent.com/_f/ab/_card.jpg'
const said = (text, more) => ({ type: 'agentMessage', text, ...more })

cases('Assistants', {
  'an artifact shows its description and screenshot': {
    web: {
      ['claude.ai/artifact/' +
        slug]: meta({ 'og:title': 'Demo &amp; Example', 'og:description': 'Move the slider.', 'og:image': image })
    },
    [`click /a/${slug}`]: 'https://claude.ai/artifact/' + slug,
    [`discord /a/${slug}`]: ['Demo & Example', '\nMove the slider.', `[${image}]`],
    [`twitter /a/${slug}`]: ['twitter:card summary_large_image', 'twitter:image ' + image]
  },
  'a shared chat shows its first final answer and nothing else': {
    web: {
      ['chatgpt.com/backend-api/wham/shared_threads/' + chat]: {
        title: 'Orbit & Sketch', turns: [
          { items: [
            { type: 'userMessage', text: 'omit prompt' }, said('omit progress', { phase: 'commentary' }),
            { type: 'fileChange', text: 'omit files' },
            said('Four planets orbit a sun.'), said('omit follow-up', { phase: 'commentary' })
          ] },
          { items: [said('omit later turn')] }
        ]
      }
    },
    [`discord /g/${chat}`]: ['https://chatgpt.com/s/' + chat, '\nFour planets orbit a sun.', '!omit', '!backend-api'],
    [`twitter /g/${chat}`]: ['twitter:title Orbit & Sketch', 'twitter:description Four planets orbit a sun.']
  },
  'a published Site shows an image from its own address': {
    web: {
      'orbit.demo.chatgpt.site/': '<title>Orbit Sketch</title>' +
      meta({ description: 'A miniature solar system', 'og:image': '/orbit.jpg' })
    },
    'discord /site/orbit.demo': ['Orbit Sketch', 'A miniature solar system', '[https://orbit.demo.chatgpt.site/orbit.jpg]']
  },
  'a Canvas shows its title without a broken image': {
    web: { 'chatgpt.com/*': '<title>ChatGPT - Physics</title>' + meta({ 'og:image': 'https://broken,host.com/cover.png' }) },
    [`discord /canvas/${canvas}`]: ['Physics', '!broken,host']
  },
  'a page behind a sign-in sends the crawler to the original': {
    web: { 'private.demo.chatgpt.site/': go('https://example.org/sign-in') },
    'discord /site/private.demo': 'https://private.demo.chatgpt.site/',
    asks: { 'example.org': 0 }
  }
})
