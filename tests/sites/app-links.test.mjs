import { cases, go } from '../cases.mjs'

const last = ({ pathname }) => pathname.split('/').pop()
const post = { reddit: 'www.reddit.com/r/comics/s/', soundcloud: 'on.soundcloud.com/', tiktok: 'vm.tiktok.com/' }

const refused = (link, targets) => ({
  web: { [link + '*']: url => go(targets[last(url)]) },
  ...Object.fromEntries(targets.flatMap((_, i) => [['link ' + link + i, 400], ['click /' + link + i, 404],
    ['discord /' + link + i, 404]]))
})

cases('App links', {
  'SoundCloud leads only to public tracks and playlists': refused(post.soundcloud, [
    'https://soundcloud.com/a/b/s-abc', 'https://soundcloud.com/a/sets/b/s-abc', 'https://soundcloud.com/a/b?secret_token=1',
    'https://on.soundcloud.com/other', 'http://soundcloud.com/a/b', 'https://evil.test/a/b', 'https://x.com/jack/status/20',
    'https://user@soundcloud.com/a/b', 'https://soundcloud.com:8080/a/b', '/a/b'
  ]),
  'Reddit leads only to Reddit posts': refused(post.reddit, [
    '//evil.test/r/a/comments/1/', 'http://www.reddit.com/r/a/comments/1/', 'https://evil.test/r/a/comments/1/',
    'https://www.reddit.com/login', 'https://www.reddit.com/r/a/s/other', 'https://x.com/jack/status/20',
    'https://user@reddit.com/comments/1', 'https://reddit.com:8080/comments/1'
  ]),
  'TikTok leads only to TikTok posts': refused(post.tiktok, [
    'https://www.tiktok.com/?_r=1', 'https://www.tiktok.com/@scout2015', 'https://vm.tiktok.com/other',
    'http://www.tiktok.com/@a/video/1', 'https://evil.test/@a/video/1', 'https://user@www.tiktok.com/@a/video/1',
    'https://www.tiktok.com:8080/@a/video/1', 'https://x.com/jack/status/20'
  ]),
  ...Object.fromEntries(Object.entries(post).map(([name, link]) => [name + ' being busy is not the same as a wrong link', {
    web: { [link + '*']: url => Number(last(url)) },
    ...Object.fromEntries([200, 302,
      404].flatMap(status => [['link ' + link + status, 400], ['click /' + link + status, 404]])),
    ...Object.fromEntries([403, 408, 429,
      500].flatMap(status => [['link ' + link + status, 503], ['discord /' + link + status, 'https://' + link + status]]))
  }]))
})
