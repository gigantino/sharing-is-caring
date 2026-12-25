import { cases, go } from '../cases.mjs'

const page = (post, statusCode = 0) => `<script id="__UNIVERSAL_DATA_FOR_REHYDRATION__" type="application/json">${JSON.stringify({
  __DEFAULT_SCOPE__: { 'webapp.i18n-translation': {}, 'webapp.video-detail': { statusCode, itemInfo: { itemStruct: post } } }
})}</script>`
const cdn = 'https://p16-common-sign.tiktokcdn-eu.com/'
const id = '6718335390845095173'
const video = 'https://www.tiktok.com/@scout2015/video/' + id

cases('TikTok', {
  'a video shares its caption, counts and cover across link forms': {
    web: {
      'www.tiktok.com/@*': page({
        id, desc: 'Guess the name', createTime: '1564234358', author: { uniqueId: 'scout2015', nickname: 'Scout' },
        video: { width: 576, height: 1024, cover: cdn + 'cover.image?x-signature=a',
          playAddr: 'https://v16.tiktok.com/video.mp4' },
        statsV2: { diggCount: '35500', commentCount: '5615', shareCount: '1', collectCount: '669', playCount: '161500' }
      })
    },
    [`click /${video}?_d=secret`]: video,
    [`discord /${video}?_d=secret`]: [
      'accent #fe2c55', `## [Scout](${video})\n-# @scout2015 · TikTok · <t:1564234358:R>\nGuess the name`,
      `[${cdn}cover.image?x-signature=a] Video by @scout2015`,
      '-# 35.5K likes · 5.6K comments · 1 share · 669 bookmarks · 161.5K views', '!secret', '!.mp4'
    ],
    [`slack /tt/${id}`]: ['og:site_name Scout (@scout2015) · TikTok', 'og:title Guess the name'],
    asks: { 'www.tiktok.com': 1 }
  },
  'a photo post shows what fits and links to the rest': {
    web: {
      'www.tiktok.com/@*': page({
        id: '75533', desc: '', author: { uniqueId: 'hullcity', nickname: 'hullcity' },
        imagePost: { images: Array.from({ length: 35 }, (_, i) => ({
          imageURL: { urlList: [cdn + i + '.jpeg?' + 's'.repeat(240)] }, imageWidth: 1290, imageHeight: 824
        })) }
      })
    },
    'discord /tt/hullcity/photo/75533': [
      `[${cdn}0.jpeg`, `[${cdn}4.jpeg`, '[View all 35 items](https://www.tiktok.com/@hullcity/photo/75533)'
    ]
  },
  'a removed post sends the crawler to the original': {
    web: { 'www.tiktok.com/@*': page(undefined, 10204) },
    'discord /tt/scout2015/123': 'https://www.tiktok.com/@scout2015/video/123'
  },
  'an app link becomes a clean link to the post': {
    web: {
      'vm.tiktok.com/Video': go('https://www.tiktok.com/@/video/' + id + '?_r=1&_d=secret&share_item_id=' + id),
      'www.tiktok.com/t/Video': go('https://www.tiktok.com/@/video/' + id + '?_r=1'),
      'vt.tiktok.com/Photo': go('https://www.tiktok.com/@hullcity/photo/' + id + '?_r=1')
    },
    'link https://vm.tiktok.com/Video/?_t=x': '/tt/' + id,
    'link /sv,es/www.tiktok.com/t/Video': '/sv,es/tt/' + id,
    'link vt.tiktok.com/Photo': '/tt/hullcity/photo/' + id,
    'click /vm.tiktok.com/Video': 'https://www.tiktok.com/@/video/' + id
  }
})
