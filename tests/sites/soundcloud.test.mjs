import { cases, go } from '../cases.mjs'

const page = (hydratable, data) => ({ href }) => '<script>window.__sc_hydration = ' +
  JSON.stringify([{ hydratable, data: { sharing: 'public', permalink_url: href, ...data } }]) + ';</script>'
const track = 'https://soundcloud.com/excision/robokitty'
const song = (title, path, more) => ({
  title, permalink_url: 'https://soundcloud.com/' + path, sharing: 'public', full_duration: 215253, duration: 30000, ...more
})
const cover = 'https://i1.sndcdn.com/art.jpg'

cases('SoundCloud', {
  'a track shows its facts, credits and the shared moment': {
    web: {
      'soundcloud.com/oembed': {
        title: 'Robo Kitty by Excision', author_name: 'Excision', thumbnail_url: cover,
        description: 'From the new album.\n\nBuy it https://example.com/buy'
      },
      'soundcloud.com/excision/robokitty': page('sound', {
        full_duration: 250432, duration: 30000, genre: 'Dubstep', label_name: 'Test Recordings',
        display_date: '2018-03-15T00:00:00Z', release_date: '2015-02-03T00:00:00Z',
        playback_count: 1405540, likes_count: 32875, comment_count: 404, reposts_count: 3756,
        user: { username: 'Excision', permalink_url: 'https://soundcloud.com/excision', followers_count: 618525 },
        publisher_metadata: { album_title: 'Codename X', explicit: true, writer_composer: 'J. Abel' }
      })
    },
    'click /sc/excision/robokitty?t=83': track + '#t=1:23',
    'discord /sc/excision/robokitty?t=83': [
      'accent #ff5500', `[Robo Kitty](${track}#t=1:23)`, 'Track · 4:10 · From 1:23', 'Codename X', 'Dubstep', 'Explicit',
      'Test Recordings', 'Released 3 Feb 2015', 'J. Abel', '1.4M plays', '32.9K likes', '404 comments', '3.8K reposts',
      '[Excision](https://soundcloud.com/excision)', '618.5K followers', 'From the new album.', `[${cover}]`,
      '1,405,540 plays', '!example.com', '!Buy it', '!2018', '!0:30'
    ],
    'preview /sc/excision/robokitty?t=83': ['discord_message ' + [
      '**Excision** · 4:10 · Timestamp 1:23 · From Codename X · Dubstep · Explicit',
      '-# Released 3 Feb 2015 · Test Recordings · Written by J. Abel',
      '1.4M plays · 32.9K likes · 404 comments · 3.8K reposts',
      track + '#t=1:23'
    ].join('\n')],
    'slack /sc/excision/robokitty': ['og:title Robo Kitty', 'Codename X', '1.4M plays', '!From 1:23'],
    asks: { 'soundcloud.com/oembed': 1, 'soundcloud.com/excision/robokitty': 1 }
  },
  'an app link still gets a card when only oEmbed answers': {
    web: {
      'on.soundcloud.com/Track': go(track + '?si=x'),
      'soundcloud.com/oembed': {
        title: 'RoboKitty by Excision', author_name: 'Excision', thumbnail_url: cover,
        description: '<p>New&nbsp;<b>release</b></p><script>hidden</script>'
      }
    },
    'link on.soundcloud.com/Track?utm_source=x&t=83': '/sc/excision/robokitty?t=83',
    'discord /on.soundcloud.com/Track': ['[RoboKitty](', 'Excision', 'New release', `[${cover}]`, '!hidden', '!si=x'],
    'slack /sc/excision/robokitty': ['og:title RoboKitty', 'Excision · SoundCloud', 'og:image ' + cover]
  },
  'the message for Discord cannot mention people, add markup or play something else': {
    web: {
      'soundcloud.com/oembed': { title: 'Song', author_name: 'DJ **@everyone** <@1234> discord.gg/example' },
      'soundcloud.com/dj/song': page('sound', { genre: '@here', label_name: 'Label [test]', likes_count: 1 })
    },
    'preview /sc/dj/song': [/discord_message [^@<>]*\n?1 like\nhttps:\/\/soundcloud\.com\/dj\/song$/,
      /discord_message (?![^]*(discord\.gg|Label \[test\]))/]
  },
  'the message drops credits that are links but keeps names with slashes': {
    web: {
      'soundcloud.com/oembed': { title: 'Song', author_name: 'AC/DC.' },
      'soundcloud.com/dj/song': page('sound', {
        genre: 'House', label_name: 'www.example.org', display_date: '2021-08-03T00:00:00Z',
        publisher_metadata: { album_title: 'example.org/release', writer_composer: 'discord.gg/invite' }
      })
    },
    'preview /sc/dj/song': ['discord_message **AC/DC.** · House\n-# Posted 3 Aug 2021\nhttps://soundcloud.com/dj/song']
  },
  'a set lists its public tracks under their own numbers and borrows a cover': {
    web: {
      'soundcloud.com/oembed': {
        title: 'Night radio by DJ', author_name: 'DJ', thumbnail_url: 'https://soundcloud.com/images/fb_placeholder.png'
      },
      'soundcloud.com/dj/sets/night-radio': page('playlist', {
        genre: 'House', track_count: 17, likes_count: 1, reposts_count: 0, display_date: '2021-08-03T00:00:00Z',
        duration: 3247119,
        is_album: true, tracks: [
          song('Private', 'other/hidden', { sharing: 'private', artwork_url: 'https://i1.sndcdn.com/hidden.jpg' }),
          song('Night Sky', 'sam/night-sky',
            { artwork_url: 'https://i1.sndcdn.com/artworks-123-large.jpg', user: { username: 'Sam' } }),
          { id: 789 }, song('Leak', 'sam/private?secret_token=SHHH'), song('Sunset [VIP]', 'dj/sunset'), song('Wrong',
            'dj/sets/mix')
        ]
      })
    },
    'discord /sc/dj/sets/night-radio': [
      'DJ', 'Album · 17 tracks · 54:07', /02 .*Night Sky.*https:\/\/soundcloud.com\/sam\/night-sky.*Sam.*3:35/,
      'Sunset \\[VIP\\]',
      'All 17 tracks', '1 like · 0 reposts', 'Posted 3 Aug 2021', '[https://i1.sndcdn.com/artworks-123-t500x500.jpg]',
      '!Private', '!hidden', '!SHHH', '!Leak', '!Wrong', '!plays'
    ],
    'preview /sc/dj/sets/night-radio': ['Night Sky', '!discord_message'],
    'slack /sc/dj/sets/night-radio': ['Night Sky']
  },
  'a long set loses whole rows before its cover, counts or translation': {
    web: {
      'translate.googleapis.com/*': [[['Mitt senaste set']]],
      'soundcloud.com/oembed': { title: 'The Set by Dee', author_name: 'Dee', description: 'My latest set',
        thumbnail_url: cover },
      'soundcloud.com/dee/sets/list': page('playlist', {
        track_count: 5, likes_count: 100, tracks: Array.from({ length: 5 }, (_, i) =>
          song('Song ' + (i + 1) + ' <'.repeat(35), 'a'.repeat(232) + '/' + 'b'.repeat(232) + i))
      })
    },
    'discord /sv/sc/dee/sets/list': ['Mitt senaste set', 'Song 1', '!Song 5', 'All 5 tracks', '100 likes', `[${cover}]`]
  },
  'a long title in another script keeps its link and artwork': {
    web: {
      'soundcloud.com/oembed': { title: 'Midnight set' },
      'soundcloud.com/aya/sets/midnight': page('playlist', {
        created_at: '2026-09-12T01:19:32Z', display_date: '2026-09-24T23:39:22Z',
        tracks: [song('夜空'.repeat(43), 'aya/night', { artwork_url: 'https://i1.sndcdn.com/night.jpg' })]
      })
    },
    'discord /sc/aya/sets/midnight': [
      'Posted 24 Sep 2026', /夜空.*…/, 'https://soundcloud.com/aya/night', '[https://i1.sndcdn.com/night.jpg]'
    ]
  },
  'a translation of a track without a caption is its title, under the original': {
    web: {
      'translate.googleapis.com/*': ({ searchParams }) => searchParams.get('q') === 'Summer day' ? [[['Sommardag']]] : 400,
      'soundcloud.com/oembed': { title: 'Summer day by Forss', author_name: 'Forss',
        description: 'Promo https://example.com' }
    },
    'discord /sv/sc/forss/summer-day': [/Summer day[^]*Sommardag/],
    'slack /sv/sc/forss/summer-day': ['Sommardag']
  },
  'a missing track sends the crawler to the original': {
    web: { 'on.soundcloud.com/missing': go(track + '-missing?si=x') },
    'discord /on.soundcloud.com/missing': track + '-missing'
  }
})
