import { cases } from '../cases.mjs'

const cdn = 'https://s.cdninstagram.com/'
const page = post => ({ contextJSON: JSON.stringify({ gql_data: { shortcode_media: post } }) })

cases('Instagram', {
  'a Reel without a display name keeps the handle and its video': {
    web: {
      'www.instagram.com/*': page({
        shortcode: 'DgtCEc7xXdk', owner: { username: 'la_vie_de', profile_pic_url: cdn + 'avatar.jpg' },
        display_url: cdn + 'poster.jpg', video_url: cdn + 'reel.mp4'
      })
    },
    'click /r/DgtCEc7xXdk': 'https://www.instagram.com/reel/DgtCEc7xXdk/',
    'discord /https://www.instagram.com/reel/DgtCEc7xXdk/?fqnt=discard': [
      `## [@la_vie_de](https://www.instagram.com/reel/DgtCEc7xXdk/)\n-# Instagram\n[${cdn}avatar.jpg]`, `[${cdn}reel.mp4]`
    ]
  },
  'a gallery shows every item or the chosen one, through short addresses': {
    web: {
      'www.instagram.com/*': page({
        shortcode: 'abc', owner: { username: 'test', profile_pic_url: 'https://other.example/avatar.jpg' },
        edge_liked_by: { count: 53 }, edge_media_to_comment: { count: 1 },
        edge_sidecar_to_children: { edges: ['a', 'b'].map(name => ({ node: { display_url: cdn + name + '.jpg' } })) }
      })
    },
    'discord /p/abc': ['https://sharing.sh/media/instagram/abc/1.jpg', '-# 53 likes · 1 comment', '!other.example'],
    'discord /p/abc?i=2': ['b.jpg', '!a.jpg'],
    'slack /p/abc?i=2': ['og:site_name @test · Instagram', 'og:title Photo by @test', `og:image ${cdn}b.jpg`, '!a.jpg'],
    'image /media/instagram/abc/1.jpg': cdn + 'b.jpg',
    'image /media/instagram/abc/0.mp4': 404,
    'image /media/instagram/abc/10.jpg': 404,
    asks: { 'www.instagram.com': 1 }
  },
  ...Object.fromEntries([
    ['a video that Telegram can play is sent as the file', 15 << 20, cdn + 'reel.mp4'],
    ['a video too large for Telegram keeps its card', (15 << 20) + 1, ['og:description A caption']],
    ['a video of unknown size keeps its card', undefined, ['og:description A caption']]
  ].map(([title, size, telegram]) => [title, {
    web: {
      's.cdninstagram.com/reel.mp4': (_, { headers }) => size && headers.get('Range') === 'bytes=0-0'
        ? new Response('x', { status: 206, headers: { 'Content-Range': 'bytes 0-0/' + size } }) : 403,
      'www.instagram.com/*': page({
        shortcode: 'abc', owner: { username: 'test' }, display_url: cdn + 'poster.jpg', video_url: cdn + 'reel.mp4',
        edge_media_to_caption: { edges: [{ node: { text: 'A caption' } }] }
      })
    },
    'telegram /r/abc': telegram,
    'telegram /sv/r/abc': ['A caption'],
    'slack /r/abc': ['A caption']
  }]))
})
