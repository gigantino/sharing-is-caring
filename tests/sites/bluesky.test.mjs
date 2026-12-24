import { cases } from '../cases.mjs'

const thread = (record, more) => ({ thread: { post: { author: { handle: 'a.test' }, record, ...more } } })

cases('Bluesky', {
  'a post shows its text and counts': {
    web: { 'public.api.bsky.app/*': thread({ text: 'Hello' }, { likeCount: 12345, replyCount: 0, repostCount: 1 }) },
    'click /b/a.test/xyz': 'https://bsky.app/profile/a.test/post/xyz',
    'discord /b/a.test/xyz': ['\nHello', '-# 12.3K likes · 0 replies · 1 repost', '!views'],
    'slack /b/a.test/xyz': ['og:title Hello', 'og:site_name @a.test · Bluesky', '12.3K likes · 0 replies · 1 repost']
  }
})
