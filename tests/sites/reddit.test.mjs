import { cases, go } from '../cases.mjs'

const post = (id, sub) => ({
  title: 'Post ' + id,
  html: `<a href="https://www.reddit.com/r/${sub}/comments/${id}/slug/">post</a>`
})

cases('Reddit', {
  'a post shows its title and subreddit in every app and asks once': {
    web: { 'www.reddit.com/oembed': post('173399', 'Physics') },
    'click /rd/173399': 'https://www.reddit.com/comments/173399',
    'discord /rd/173399': ['r/Physics', '\nPost 173399', '!r/all', '!/slug/'],
    'slack /rd/173399': ['og:title Post 173399', 'og:site_name r/Physics · Reddit'],
    'telegram /rd/173399': ['Post 173399', 'r/Physics'],
    asks: { 'www.reddit.com/oembed': 1 }
  },
  'an app link opens and previews the post it points to': {
    web: {
      'www.reddit.com/r/comics/s/TjDGhcl22d': go('/r/comics/comments/15iyszj/slug/?share_id=1', 301),
      'www.reddit.com/oembed': post('15iyszj', 'comics')
    },
    'link www.reddit.com/r/comics/s/TjDGhcl22d?share_id=1': '/rd/15iyszj',
    'link /sv,es/www.reddit.com/r/comics/s/TjDGhcl22d': '/sv,es/rd/15iyszj',
    'click /www.reddit.com/r/comics/s/TjDGhcl22d?share_id=1': 'https://www.reddit.com/comments/15iyszj',
    'discord /www.reddit.com/r/comics/s/TjDGhcl22d': ['Post 15iyszj', '!share_id'],
    asks: { 'www.reddit.com/r/comics/s/': 1, 'www.reddit.com/oembed': 1 }
  },
  'a comment keeps its author and must be the one in the link': {
    web: {
      'www.reddit.com/oembed': {
        author_name: 'Guest', title: 'The discussion',
        html: '<a href="https://www.reddit.com/r/rust/comments/123/comment/abc/">Comment</a>' +
          '<a href="https://www.reddit.com/r/rust/comments/123/slug/">thread</a>'
      }
    },
    'click /rd/123/comment/abc': 'https://www.reddit.com/comments/123/comment/abc',
    'discord /rd/123/comment/abc': [
      '[Comment by u/Guest in r/rust](https://www.reddit.com/comments/123/comment/abc)', '\nThe discussion'
    ],
    'discord /rd/123/comment/xyz': 'https://www.reddit.com/comments/123/comment/xyz'
  },
  'a refused lookup sends the crawler to the post': {
    web: { 'www.reddit.com/oembed': 403 },
    'discord /rd/173399?utm_source=x': 'https://www.reddit.com/comments/173399',
    'preview /rd/173399': 404
  }
})
