import { cases, go, meta } from '../cases.mjs'

const mp4 = (url, bitrate) => ({ content_type: 'video/mp4', bitrate, url })
const clip = (name, more) => ({
  media_url_https: `https://pbs.twimg.com/${name}.jpg`,
  video_info: { variants: [mp4(`https://video.twimg.com/${name}.mp4`)] }, ...more
})
const photo = (name, more) => ({ media_url_https: `https://pbs.twimg.com/${name}.jpg`, ...more })
const sam = { name: 'Sam', screen_name: 'sam' }
const jpeg = data => Buffer.from(data, 'base64')
const dark = jpeg('/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDACgcHiMeGSgjISMtKygwPGRBPDc3PHtYXUlkkYCZlo+AjIqgtObDoKrarYqMyP/L2u71////m8H////6/+b9//j/2wBDASstLTw1PHZBQXb4pYyl+Pj4+Pj4+Pj4+Pj4+Pj4+Pj4+Pj4+Pj4+Pj4+Pj4+Pj4+Pj4+Pj4+Pj4+Pj4+Pj4+Pj/wAARCAAIAAgDASIAAhEBAxEB/8QAFQABAQAAAAAAAAAAAAAAAAAAAAX/xAAUEAEAAAAAAAAAAAAAAAAAAAAA/8QAFAEBAAAAAAAAAAAAAAAAAAAAAP/EABQRAQAAAAAAAAAAAAAAAAAAAAD/2gAMAwEAAhEDEQA/AIwAP//Z')
const light = jpeg('/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDACgcHiMeGSgjISMtKygwPGRBPDc3PHtYXUlkkYCZlo+AjIqgtObDoKrarYqMyP/L2u71////m8H////6/+b9//j/2wBDASstLTw1PHZBQXb4pYyl+Pj4+Pj4+Pj4+Pj4+Pj4+Pj4+Pj4+Pj4+Pj4+Pj4+Pj4+Pj4+Pj4+Pj4+Pj4+Pj4+Pj/wAARCAAIAAgDASIAAhEBAxEB/8QAFQABAQAAAAAAAAAAAAAAAAAAAAP/xAAUEAEAAAAAAAAAAAAAAAAAAAAA/8QAFQEBAQAAAAAAAAAAAAAAAAAAAwT/xAAUEQEAAAAAAAAAAAAAAAAAAAAA/9oADAMBAAIRAxEAPwCIA1b/2Q==')
const film = (name, seconds) => clip(name, {
  video_info: { duration_millis: seconds * 1000 - 317, variants: [mp4(`https://video.twimg.com/${name}.mp4`)] }
})
const byline = '## [Sam](https://x.com/sam/status/20)\n-# @sam · X'

cases('X', {
  'a click opens the post and drops the tracking': {
    'click /x.com/jack/status/20?ref=discard': 'https://x.com/jack/status/20',
    'click /sv,es/x/20': 'https://x.com/i/status/20'
  },
  'a video shows its author, text, description and counts': {
    tweet: {
      id_str: '20', user: { ...sam, profile_image_url_https: 'https://pbs.twimg.com/profile_images/sam_normal.jpg' },
      text: 'Sky today https://t.co/abc', created_at: '2026-12-13T08:53:44.000Z', favorite_count: 1550, reply_count: 0,
      mediaDetails: [clip('clouds', { url: 'https://t.co/abc', ext_alt_text: 'Clouds above the city' })]
    },
    'discord /x/20': [
      byline + ' · <t:1797152024:R>\nSky today\n[https://pbs.twimg.com/profile_images/sam_200x200.jpg]\n' +
      '[https://video.twimg.com/clouds.mp4] Clouds above the city\n-# 1.6K likes · 0 replies',
      '1,550 likes · 0 replies', '!views'
    ],
    'discord /https://twitter.com/sam/status/20?s=19': ['og:url https://x.com/sam/status/20', '!s=19'],
    asks: { chromium: 1 }
  },
  'Slack leads with the text and Telegram with the author': {
    tweet: {
      id_str: '20', user: { name: 'Tesla Europe & Africa', screen_name: 'teslaeurope',
        profile_image_url_https: 'https://pbs.twimg.com/profile_images/tesla_normal.jpg' },
      text: 'EU countries have voted 🇪🇺', favorite_count: 42516, reply_count: 1878, retweet_count: 5694
    },
    'slack /x/20': [
      'og:title EU countries have voted 🇪🇺', 'twitter:title EU countries have voted 🇪🇺', 'og:site_name Tesla Europe & Africa (@teslaeurope) · X',
      'og:description 42.5K likes · 1.9K replies · 5.7K reposts',
      'og:image https://pbs.twimg.com/profile_images/tesla_200x200.jpg',
      'twitter:card summary'
    ],
    'telegram /x/20': ['og:title Tesla Europe & Africa (@teslaeurope)', 'og:description EU countries have voted 🇪🇺',
      '!og:image']
  },
  'a black poster gives way to a later frame, except in Discord, which plays the video': {
    web: { 'pbs.twimg.com/dark': dark, 'pbs.twimg.com/light': light, 'video.twimg.com/dark.mp4': 'clip' },
    tweet: {
      id_str: '20', user: { name: 'Kit', screen_name: 'kit' }, text: 'BLOOD', favorite_count: 2103,
      mediaDetails: [film('dark', 224), film('light', 7)]
    },
    'slack /x/20': [
      'og:title BLOOD', 'og:site_name Kit (@kit) · X', 'og:description 3:44 video · 2.1K likes',
      'og:image https://sharing.sh/media/x/20/0.jpg', 'og:video https://video.twimg.com/dark.mp4'
    ],
    'slack /x/kit/20/v2': ['og:description 0:07 video · 2.1K likes', 'og:image https://pbs.twimg.com/light.jpg'],
    'telegram /x/20': ['og:image https://sharing.sh/media/x/20/0.jpg', '!3:44'],
    'discord /x/20': ['og:image https://pbs.twimg.com/dark.jpg', '!/media/', '!3:44'],
    'image /media/x/20/0.jpg': '960 wide at 5s of 4 bytes',
    'image /media/x/20/1.jpg': 'https://pbs.twimg.com/light.jpg',
    'image /media/x/20/2.jpg': 404,
    'image /media/x/20/quote-0.jpg': 404,
    asks: { 'pbs.twimg.com/dark': 1, 'pbs.twimg.com/light': 1, 'video.twimg.com/dark.mp4': 1 }
  },
  'a GIF loops in Discord and Slack and stays a video elsewhere': {
    web: { 'video.twimg.com/loop.mp4': 'clip' },
    tweet: { id_str: '20', user: sam, text: 'Look', mediaDetails: [photo('still'), clip('loop', { type: 'animated_gif' })] },
    'discord /x/20': ['[https://pbs.twimg.com/still.jpg]', '[https://sharing.sh/media/x/20/1.gif]', '!loop.mp4'],
    'slack /x/sam/20/v2': ['og:image https://sharing.sh/media/x/20/1.gif', '!og:video'],
    'telegram /x/sam/20/v2': ['og:video https://video.twimg.com/loop.mp4', '!.gif'],
    'image /media/x/20/1.gif': 'https://pbs.twimg.com/loop.jpg',
    'image /media/x/20/0.gif': 404
  },
  'a quoted video with a black poster gets a frame too': {
    web: { 'pbs.twimg.com/dark': dark, 'video.twimg.com/dark.mp4': 'clip' },
    tweet: {
      id_str: '20', user: sam, text: 'Look',
      quoted_tweet: { id_str: '21', user: { name: 'Kit', screen_name: 'kit' }, text: 'BLOOD', mediaDetails: [film('dark', 3)] }
    },
    'slack /x/20': ['og:image https://sharing.sh/media/x/20/quote-0.jpg', '0:03 video'],
    'image /media/x/20/quote-0.jpg': '960 wide at 1s of 4 bytes'
  },
  'only media from X is shown, in order, and one item can be selected': {
    tweet: {
      id_str: '20', user: { screen_name: 'sam', profile_image_url_https: 'https://example.org/avatar' },
      mediaDetails: [
        photo('1', { ext_alt_text: 'Ocean' }), clip('2'), { media_url_https: 'https://example.org/3.jpg' },
        photo('4', { video_info: { variants: [mp4('https://example.org/4.mp4')] } })
      ]
    },
    'discord /x/20': [
      '[https://pbs.twimg.com/1.jpg] Ocean\n[https://video.twimg.com/2.mp4]\n[https://pbs.twimg.com/4.jpg]', '!example.org'
    ],
    'discord /x/sam/20/v2': ['[https://video.twimg.com/2.mp4]', '!1.jpg', '!4.jpg'],
    'discord /x/sam/20/p3': ['!4.jpg'],
    'discord /x/sam/20/v4': ['[https://pbs.twimg.com/4.jpg]', '!1.jpg']
  },
  'a quote keeps both authors, its own media and the outer counts': {
    tweet: {
      id_str: '20', user: { name: 'Sam 🗜️', screen_name: 'sam' }, lang: 'en',
      text: 'Already in English https://t.co/quote', favorite_count: 7,
      entities: { urls: [{ url: 'https://t.co/quote', expanded_url: 'https://twitter.com/thijs/status/21?s=20' }] },
      quoted_tweet: {
        id_str: '21', user: { name: 'thijs', screen_name: 'thijs' }, favorite_count: 987,
        text: 'The original post.\n\nSecond paragraph. https://t.co/video',
        mediaDetails: [clip('poster', { url: 'https://t.co/video' })]
      }
    },
    'discord /en/x/20': [
      '## [Sam](https://x.com/sam/status/20) 🗜️\n-# @sam · X\nAlready in English\n' +
      '>>> **[thijs](https://x.com/thijs/status/21)**  @thijs\nThe original post.\n\nSecond paragraph.\n' +
      '[https://video.twimg.com/poster.mp4]\n-# 7 likes', 'og:video https://video.twimg.com/poster.mp4', '!t.co/',
      '!987 likes'
    ],
    'slack /en/x/20': [
      'og:title Already in English — @thijs: The original post.', 'twitter:image https://pbs.twimg.com/poster.jpg',
      '!987 likes'
    ]
  },
  'long quotes keep separate galleries, links to the rest and the counts': {
    tweet: {
      id_str: '20', user: sam, text: 'Outer caption. '.repeat(150), favorite_count: 77,
      mediaDetails: [photo('outside', { ext_alt_text: 'Some alt text. '.repeat(60) })],
      quoted_tweet: {
        id_str: '21', user: { name: 'Lee', screen_name: 'lee' }, mediaDetails: [photo('a'), photo('b')],
        text: 'Inside **the quote**. '.repeat(170) + 'https://example.org/source'
      }
    },
    'discord /x/20': [
      /Outer caption\.[^\n]*\n?.*Read full post.*sam\/status\/20[^]*\[https:\/\/pbs\.twimg\.com\/outside\.jpg\]/,
      'Inside \\*\\*the quote\\*\\*',
      '[Read full post](https://x.com/lee/status/21)', '<https://example.org/source>',
      '[https://pbs.twimg.com/a.jpg]\n[https://pbs.twimg.com/b.jpg]',
      '-# 77 likes'
    ]
  },
  'a repost shows the original once': {
    tweet: {
      id_str: '20', user: sam, text: 'RT @seed_bank: Hello',
      retweeted_status: { id_str: '21', user: { name: '🌱', screen_name: 'seed_bank' }, text: 'Hello' }
    },
    'discord /x/20': [/Reposted[^]*>>> \*\*🌱\*\*  \[@seed_bank\]\(https:\/\/x\.com\/seed_bank\/status\/21\)\nHello$/, '!RT @']
  },
  'an unavailable quote, a card and a second quote stay links': {
    tweet: {
      id_str: '20', user: sam, text: 'Outer https://example.org/article-old', mediaDetails: [photo('photo')],
      card: { url: 'https://example.org/article',
        binding_values: { thumbnail_image: { image_value: { url: 'https://pbs.twimg.com/card.jpg' } } } },
      quoted_tweet: { id_str: '21', user: { name: 'Lee', screen_name: 'lee' }, text: 'Inner', quoted_tweet: { id_str: '22' } }
    },
    'discord /x/20': [
      'Outer <https://example.org/article-old>\n\n<https://example.org/article>\n' +
      '[https://pbs.twimg.com/photo.jpg]\n[https://pbs.twimg.com/card.jpg]',
      'Inner\n\n<https://x.com/i/status/22>'
    ]
  },
  'a page about another post is never used': {
    web: {
      'x.com/i/status/*': go('/sam/status/21', 307),
      'x.com/sam/status/21': meta({
        'og:url': 'https://x.com/sam/status/21', 'og:title': 'Sam (@sam) on X', 'og:description': 'Hi'
      })
    },
    'discord /x/21': ['\nHi'],
    'discord /x/20': 'https://x.com/i/status/20'
  }
})
