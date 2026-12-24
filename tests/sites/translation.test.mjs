import { cases } from '../cases.mjs'

const google = words => ({ searchParams }) => {
  const word = words[searchParams.get('tl')]
  return word ? [[[word]], null, 'en'] : 429
}
const spanish = 'Una nueva publicación'
const tweet = { id_str: '20', user: { screen_name: 'sam' }, text: 'A new post' }
const bluesky = langs => ({ thread: { post: { author: { handle: 'a.test' }, record: { text: 'Hello', langs } } } })

cases('Translation', {
  'two languages keep their order, the links, the names and the media': {
    tweet: {
      ...tweet, text: 'Hi @sam https://example.org/a_b?t=5', favorite_count: 7,
      mediaDetails: [{ media_url_https: 'https://pbs.twimg.com/clouds.jpg' }]
    },
    web: {
      'translate.googleapis.com/*': ({ searchParams }) => searchParams.get('q') !== 'Hi [0] [1]' ? 400
        : [[[searchParams.get('tl') === 'sv' ? 'Hej ' : 'Hola '], ['[0] [1]']], null, 'en']
    },
    'link /sv,es/x.com/sam/status/20?s=19': '/sv,es/x/sam/20',
    'click /sv,es/x.com/sam/status/20?s=19': 'https://x.com/sam/status/20',
    'discord /sv,es/x/sam/20': [
      /Svenska\nHej @sam <https:\/\/example\.org\/a_b\?t=5>[^]*Español\nHola @sam <https:\/\/example\.org\/a_b\?t=5>/,
      '[https://pbs.twimg.com/clouds.jpg]', '-# 7 likes'
    ],
    'slack /sv,es/x/sam/20': [/og:title Hej @sam /, /og:description [^]*Hej[^]*Hola/],
    'discord /x/sam/20': ['Hi @sam', '!Hej'],
    asks: { 'translate.googleapis.com': 2 }
  },
  'a post already in the language is shown as it is': {
    tweet: { ...tweet, lang: 'en' },
    web: { 'translate.googleapis.com/*': google({ en: 'Reworded', es: spanish }) },
    'discord /en/x/20': ['\nA new post', '!Original'],
    'discord /en,es/x/20': ['-# Original · English\nA new post\n\n-# Translated · Español\n' + spanish, '!Reworded'],
    'discord /es,en/x/20': ['-# Translated · Español\n' + spanish + '\n\n-# Original · English\nA new post'],
    'discord /es/x/20': ['-# Translated · Español\n' + spanish, '!A new post']
  },
  'one failed language leaves the other, and two leave the original': {
    tweet,
    web: { 'translate.googleapis.com/*': google({ es: spanish }) },
    'discord /sv,es/x/20': ['Español\n' + spanish, '!Svenska'],
    'discord /sv/x/20': ['\nA new post', '!Translated']
  },
  'a single known language on Bluesky needs no translation': {
    web: { 'public.api.bsky.app/*': bluesky(['en']) },
    'discord /en/b/a.test/xyz': ['\nHello'],
    asks: { 'translate.googleapis.com': 0 }
  },
  'several possible languages on Bluesky do': {
    web: { 'public.api.bsky.app/*': bluesky(['en', 'fr']), 'translate.googleapis.com/*': google({ en: 'Hello there' }) },
    'discord /en/b/a.test/xyz': ['Hello'],
    asks: { 'translate.googleapis.com': 1 }
  },
  'a YouTube title is translated and the player and channel stay': {
    web: {
      'translate.googleapis.com/*': google({ sv: 'Jag på zoo', es: 'Yo en el zoo' }),
      'www.youtube.com/oembed': { title: 'Me at the zoo', author_name: 'jawed',
        thumbnail_url: 'https://i.ytimg.com/thumbnail.jpg' },
      'www.youtube.com/watch': 'ytInitialPlayerResponse = {"videoDetails":{"videoId":"jNQXAC9IVRw","viewCount":"321"}};'
    },
    'discord /sv,es/jNQXAC9IVRw?t=5': [
      'og:title SV Jag på zoo · ES Yo en el zoo · 321 views', 'og:description jawed',
      'og:video:url https://www.youtube.com/embed/jNQXAC9IVRw?start=5'
    ]
  }
})
