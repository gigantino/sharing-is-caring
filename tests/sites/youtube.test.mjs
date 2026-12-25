import { cases } from '../cases.mjs'

const id = 'jNQXAC9IVRw'
const embed = 'https://www.youtube.com/embed/' + id
const oembed = { title: 'The video', author_name: 'Creator', width: 200, height: 150,
  thumbnail_url: 'https://i.ytimg.com/thumbnail.jpg' }
const player = 'ytInitialPlayerResponse = ' + JSON.stringify({
  videoDetails: { videoId: id, viewCount: '321', shortDescription: 'Watch https://example.org/next' },
  microformat: { playerMicroformatRenderer: { likeCount: '14' } }
}) + ';</script>'

const suspicious = 'ytInitialPlayerResponse = {"playabilityStatus":{"status":"LOGIN_REQUIRED"}};</script><script>var ytInitialData = '
  + '{"loggingDirectives":{"visibility":{"types":["compositeVideoPrimaryInfoRenderer","secondaryResults"]}},"results":[{'
  + '"originalViewCount":"4077705587","likeCountIfIndifferentNumber":"16153646","subscribeButton":{},'
  + '"attributedDescription":{"content":"Out \\"now\\"","styleRuns":[]},"headerRuns":[]},'
  + '{"compositeVideoPrimaryInfoRenderer":{}}],"secondaryResults":{"more":"' + 'x'.repeat(600_000) + '"}};</script>'

const endless = () => new Response(new ReadableStream({
  start(controller) {
    controller.enqueue(new TextEncoder().encode('x'.repeat(900_000) + '<script>var ' + player))
  },
  pull: () => new Promise(() => {})
}))

cases('YouTube', {
  'a click opens the video at its moment, on phones without a second redirect': {
    [`click /${id}`]: 'https://www.youtube.com/watch?v=' + id,
    [`click /youtu.be/${id}?t=1m5s&si=discard`]: `https://www.youtube.com/watch?v=${id}&t=65s`,
    [`phone /sv/${id}?t=5`]: `https://m.youtube.com/watch?v=${id}&t=5s`
  },
  'every app gets the player, and Discord the counts in its title': {
    web: { 'www.youtube.com/oembed': oembed, 'www.youtube.com/watch': player },
    [`discord /${id}?t=5`]: [
      'og:title The video · 321 views · 14 likes', 'Creator\n\nWatch https://example.org/next', 'og:type video.other',
      'twitter:card player', 'og:image https://i.ytimg.com/thumbnail.jpg', `og:video:url ${embed}?start=5`,
      `og:video:secure_url ${embed}?start=5`, `twitter:player ${embed}?start=5`, 'twitter:player:height 150', '!accent',
      '!og:video:type'
    ],
    [`slack /youtu.be/${id}?t=1m5s`]: [`twitter:player ${embed}?start=65`, 'og:title The video\n', '321 views · 14 likes'],
    [`discord /youtube.com/shorts/${id}`]: [`og:video:url ${embed}\n`],
    [`discord /${id}?t=65&list=PLabc&index=3&lc=Ugj.123`]: [
      `og:video:url ${embed}?start=65&listType=playlist&list=PLabc&index=3`,
      `og:url https://www.youtube.com/watch?v=${id}&t=65s&list=PLabc&index=3&lc=Ugj.123`
    ]
  },
  'the counts come from the start of a watch page that never ends': {
    web: { 'www.youtube.com/oembed': oembed, 'www.youtube.com/watch': endless },
    [`discord /${id}`]: ['og:title The video · 321 views · 14 likes']
  },
  'the page still has the details when YouTube takes us for a bot': {
    web: { 'www.youtube.com/oembed': oembed, 'www.youtube.com/watch': suspicious },
    [`telegram /${id}`]: ['Creator\n\nOut "now"\n\n4,077,705,587 views · 16,153,646 likes']
  },
  'the player works when YouTube withholds the counts': {
    web: { 'www.youtube.com/oembed': oembed, 'www.youtube.com/watch': 429 },
    [`discord /${id}?t=5`]: ['og:title The video\n', `og:video:url ${embed}?start=5`, '!likes', '!views']
  }
})
