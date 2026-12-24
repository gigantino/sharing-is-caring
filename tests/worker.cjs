const assert = require('node:assert/strict')
const { readFile } = require('node:fs/promises')
const { readFileSync } = require('node:fs')
const { test } = require('node:test')
const { Miniflare } = require('miniflare')

const origin = 'https://sharing.sh'
const parserPath = '/pkg/links_bg.wasm?v=6'

async function browserParser(t) {
  const calls = []
  t.mock.method(globalThis, 'fetch', async url => {
    calls.push(url)
    return new Response(await readFile(url), { headers: { 'Content-Type': 'application/wasm' } })
  })
  const { shorten } = await import('../assets/shorten.js')
  return { calls, shorten, ...await import('../assets/share.js') }
}

test('browser Wasm omits installation-specific build metadata', async () => {
  const wasm = await WebAssembly.compile(await readFile('assets/pkg/links_bg.wasm'))
  assert.deepEqual(WebAssembly.Module.customSections(wasm, 'producers'), [])
})

test('the browser parser shortens URLs without sending them to the Worker', async t => {
  const { calls, shorten } = await browserParser(t)
  assert.equal(await shorten('https://x.com/kitlangton/status/2132036234663109088?s=19'), '/x/kitlangton/2132036234663109088')
  assert.equal(await shorten('https://youtu.be/jNQXAC9IVRw?si=abc&t=1m5s'), '/jNQXAC9IVRw?t=65')
  assert.equal(await shorten('https://youtu.be/jNQXAC9IVRw?list=PLabc&t=1m5s&index=03&lc=Ugj.123'), '/jNQXAC9IVRw?t=65&list=PLabc&index=3&lc=Ugj.123')
  assert.equal(await shorten('https://www.reddit.com/r/rust/comments/123/slug/abc/'), '/rd/123/comment/abc')
  assert.equal(await shorten('https://soundcloud.com/excision/robokitty#t=1:23'), '/sc/excision/robokitty?t=83')
  assert.equal(await shorten('https://www.alphaxiv.org/abs/2612.video-review-v2'), '/alpha/2612.video-review-v2')
  assert.equal(await shorten('https://instagram.com/p/abc/?igsh=abc&img_index=2'), '/p/abc?i=2')
  assert.equal(await shorten('https://instagram.com/reel/abc/?cnvx=abc'), '/r/abc')
  assert.equal(await shorten('https://bsky.app/profile/a.test/post/xyz?utm_source=abc'), '/b/a.test/xyz')
  assert.equal(await shorten('https://www.tiktok.com/@scout2015/video/6718335390845095173?_t=abc'), '/tt/scout2015/6718335390845095173')
  assert.equal(await shorten('https://example.org/a'), undefined)
  assert.equal(calls.length, 1)
  assert.ok(calls[0].href.endsWith(parserPath))
})

function worker(t, upstream, setup) {
  const init = setup ? `(${setup})();\n` : ''
  const calls = []
  function handler(req) {
    const url = new URL(req.url)
    calls.push(url)
    return upstream(url, req.headers)
  }
  const mf = new Miniflare({
    cf: false,
    workers: [{
      config: {
        name: 'sharing-is-caring',
        compatibilityDate: '2026-10-01',
        manifest: {
          mainModule: 'index.js',
          modules: {
            'index.js': { type: 'esm', contents: init + readFileSync('build/index.js', 'utf8') },
            'index_bg.wasm': { type: 'wasm', contents: readFileSync('build/index_bg.wasm') }
          }
        },
        env: { X_WIDGET: { type: 'fetcher', handler } }
      },
      dev: { outboundService: { type: 'fetcher', handler } }
    }]
  })
  t.after(() => mf.dispose())
  const request = (path, options = {}) => mf.dispatchFetch(origin + path, {
    redirect: 'manual', headers: { 'User-Agent': 'Discordbot/2.0' }, ...options
  })
  request.calls = calls
  return request
}

async function visit(request, path, destination, agent = 'Mozilla') {
  const response = await request(path, { headers: { 'User-Agent': agent } })
  assert.equal(response.status, 307, path)
  assert.equal(response.headers.get('Location'), destination, path)
  assert.equal(response.headers.get('Cache-Control'), 'private, max-age=86400')
  assert.equal(response.headers.get('Vary'), 'User-Agent')
  assert.equal(response.headers.get('Content-Length') ?? '0', '0')
  assert.equal(await response.text(), '')
}

const slackbot = {
  headers: {
    'User-Agent': 'Slackbot-LinkExpanding 1.0 (+https://api.slack.com/robots)',
    Range: 'bytes=0-32768'
  }
}

function discord(html, accent) {
  const [, raw] = html.match(/<script id="discord:component-embed" type="application\/json">(.*?)<\/script>/)
  assert.ok(Buffer.byteLength(raw) <= 3000)
  const { component } = JSON.parse(raw)
  assert.equal(component.type, 17)
  assert.ok(Number.isInteger(component.accent_color))
  if (accent !== undefined) assert.equal(component.accent_color, accent)
  assert.doesNotMatch(raw, /"type":[12]\b/)
  return component.components
}

test('only clean SoundCloud and Reddit app links leave the browser', async t => {
  const { shorten, linkLanguages } = await browserParser(t)
  const path = '/sc/forss/flickermood'
  assert.equal(await shorten('https://soundcloud.com/Forss/Flickermood?utm_source=x'), path)
  assert.deepEqual(linkLanguages(path, origin), [])
  assert.deepEqual(linkLanguages('/rd/173399', origin), [])
  const { destination } = await import('../assets/pkg/links.js')
  assert.equal(destination('/www.reddit.com/r/comics/s/TjDGhcl22d', 'Mozilla'), undefined)
  assert.equal(destination('/r/comics/s/TjDGhcl22d', 'Mozilla'), undefined)
  const post = t.mock.method(globalThis, 'fetch', async (url, options) => {
    assert.equal(url, '/link')
    assert.equal(options.method, 'POST')
    assert.equal(options.headers['Content-Type'], 'text/plain')
    return new Response(path)
  })
  assert.equal(await shorten('redd.it/173399'), '/rd/173399')
  assert.equal(await shorten('reddit.com/r/Physics/comments/173399/slug/?utm_source=x'), '/rd/173399')
  assert.equal(await shorten('https://soundcloud.com/a/sets/b'), '/sc/a/sets/b')
  assert.equal(await shorten('https://example.org/a'), undefined)
  assert.equal(await shorten('on.soundcloud.com/Token?secret_token'), undefined)
  assert.equal(post.mock.callCount(), 0)
  for (const prefix of ['', '/sv,es/']) {
    const reddit = 'www.reddit.com/r/comics/s/TjDGhcl22d'
    const result = (prefix || '/') + 'rd/15iyszj'
    post.mock.mockImplementationOnce(async () => new Response(result))
    assert.equal(await shorten(prefix + reddit + '?share_id=1'), result)
    assert.equal(post.mock.calls.at(-1).arguments[1].body, prefix + 'https://' + reddit)
    assert.equal(await shorten(prefix + 'on.soundcloud.com/Token?utm_source=x'), path)
    assert.equal(post.mock.calls.at(-1).arguments[1].body, prefix + 'https://on.soundcloud.com/Token')
  }
  post.mock.mockImplementationOnce(async () => new Response('Bad', { status: 400 }))
  assert.equal(await shorten('on.soundcloud.com/Bad'), undefined)
  post.mock.mockImplementationOnce(async () => new Response('Busy', { status: 503 }))
  await assert.rejects(() => shorten('on.soundcloud.com/Busy'), /unavailable/i)
  assert.equal(post.mock.callCount(), 6)
})

test('SoundCloud app links resolve once to a public track or playlist', async t => {
  const target = 'https://soundcloud.com/excision/robokitty'
  let location = target + '?utm_source=app'
  const request = worker(t, () => new Response(null, { status: 302, headers: { location } }))
  const token = 'on.soundcloud.com/Ab_1?utm_source=x'
  const post = (body = token) => request('/link', { method: 'POST', body })
  assert.equal(await (await post()).text(), '/sc/excision/robokitty')
  await visit(request, '/' + token, target)
  assert.equal(await (await post('/sv,es/' + token + '&t=83')).text(), '/sv,es/sc/excision/robokitty?t=83')
  assert.equal(await (await post()).text(), '/sc/excision/robokitty')
  location = 'https://www.soundcloud.com/Artist/sets/Name?si=x'
  assert.equal(await (await post('on.soundcloud.com/Other')).text(), '/sc/artist/sets/name')
  assert.deepEqual(request.calls.map(url => url.href), ['https://on.soundcloud.com/Ab_1', 'https://on.soundcloud.com/Other'])
  for (location of [
    target + '/s-abc', 'https://soundcloud.com/artist/sets/name/s-abc', target + '?secret_token=1',
    'https://on.soundcloud.com/other', 'http://soundcloud.com/a/b', 'https://evil.test/a/b',
    'https://x.com/jack/status/20', 'https://user@soundcloud.com/a/b', 'https://soundcloud.com:8080/a/b',
    '/a/b', target + '?x=a b'
  ]) {
    request.calls.length = 0
    const response = await post('on.soundcloud.com/invalid')
    assert.equal(response.status, 400, location)
    assert.equal(await response.text(), 'Unsupported post URL.')
    assert.equal(request.calls.length, 1)
  }
  location = target + '/s-abc'
  for (const agent of ['Mozilla', 'Discordbot']) {
    request.calls.length = 0
    const response = await request('/on.soundcloud.com/invalid', { headers: { 'User-Agent': agent } })
    assert.equal(response.status, 404)
    assert.equal(response.headers.get('Location'), null)
    assert.equal(request.calls.length, 1)
  }
})

test('Reddit app links follow one redirect to a Reddit post', async t => {
  let location
  const request = worker(t, () => new Response(null, { status: 301, headers: { location } }))
  const token = 'www.reddit.com/r/comics/s/TjDGhcl22d?share_id=1'
  const post = (body = token) => request('/link', { method: 'POST', body })
  for (location of ['/r/comics/comments/15iyszj/slug/?share_id=1', 'https://old.reddit.com/r/comics/comments/15iyszj/slug/']) {
    assert.equal(await (await post()).text(), '/rd/15iyszj')
    assert.equal(await (await post('/sv,es/' + token)).text(), '/sv,es/rd/15iyszj')
    await visit(request, '/' + token, 'https://www.reddit.com/comments/15iyszj')
  }
  assert.deepEqual(request.calls.map(url => url.href), Array(1).fill('https://www.reddit.com/r/comics/s/TjDGhcl22d'))
  for (location of [
    '//evil.test/r/a/comments/1/', 'http://www.reddit.com/r/a/comments/1/', 'https://evil.test/r/a/comments/1/',
    'https://www.reddit.com/login', 'https://www.reddit.com/r/a/s/other', 'https://x.com/jack/status/20',
    'https://user@reddit.com/comments/1', 'https://reddit.com:8080/comments/1', 'https://np.reddit.com/comments/1'
  ]) {
    request.calls.length = 0
    assert.equal((await post('www.reddit.com/r/comics/s/invalid')).status, 400, location)
    assert.equal(request.calls.length, 1)
    assert.equal((await request('/www.reddit.com/r/comics/s/invalid')).status, 404, location)
    assert.equal(request.calls.length, 2)
  }
})

test('TikTok app links follow one redirect to a post without its tracking', async t => {
  const id = '7495753295512849719'
  let location = 'https://www.tiktok.com/@/video/' + id + '?_r=1&_d=secret&u_code=user&share_item_id=' + id
  const request = worker(t, () => new Response(null, { status: 302, headers: { location } }))
  const post = body => request('/link', { method: 'POST', body })
  for (const token of ['vm.tiktok.com/ZMBW4hGqy', 'vt.tiktok.com/ZS4YoeRv2', 'www.tiktok.com/t/ZMBW4hGqy']) {
    request.calls.length = 0
    assert.equal(await (await post('https://' + token + '/?_t=x')).text(), '/tt/' + id)
    assert.equal(await (await post('/sv,es/' + token)).text(), '/sv,es/tt/' + id)
    await visit(request, '/' + token, 'https://www.tiktok.com/@/video/' + id)
    assert.deepEqual(request.calls.map(url => url.href), ['https://' + token])
  }
  location = 'https://www.tiktok.com/@hullcity/photo/' + id + '?_r=1'
  assert.equal(await (await post('vm.tiktok.com/Photo')).text(), '/tt/hullcity/photo/' + id)
  for (location of [
    'https://www.tiktok.com/?_r=1', 'https://www.tiktok.com/@scout2015', 'https://vm.tiktok.com/other',
    'http://www.tiktok.com/@a/video/1', 'https://evil.test/@a/video/1', 'https://user@www.tiktok.com/@a/video/1',
    'https://www.tiktok.com:8080/@a/video/1', 'https://x.com/jack/status/20'
  ]) {
    request.calls.length = 0
    assert.equal((await post('vm.tiktok.com/expired')).status, 400, location)
    assert.equal(request.calls.length, 1)
  }
})

function tiktokPage(post, statusCode = 0) {
  const detail = { statusCode, itemInfo: { itemStruct: post } }
  const data = { __DEFAULT_SCOPE__: { 'webapp.i18n-translation': {}, 'webapp.video-detail': detail, 'webapp.a-b': {} } }
  return new Response('<script id="__UNIVERSAL_DATA_FOR_REHYDRATION__" type="application/json">' +
    JSON.stringify(data) + '</script>', { headers: { 'Content-Type': 'text/html' } })
}

test('a TikTok video shares its caption, counts and cover across link forms', async t => {
  const id = '6718335390845095173'
  const cover = 'https://p16-common-sign.tiktokcdn-eu.com/cover.image?x-signature=a'
  const request = worker(t, () => tiktokPage({
    id, desc: 'Guess the name', createTime: '1564234358',
    author: { uniqueId: 'scout2015', nickname: 'Scout' },
    video: { width: 576, height: 1024, cover, playAddr: 'https://v16-webapp-prime.tiktok.com/video.mp4' },
    statsV2: { diggCount: '35500', commentCount: '5615', shareCount: '1', collectCount: '669', playCount: '161500' }
  }))
  const original = 'https://www.tiktok.com/@scout2015/video/' + id
  const html = await (await request('/' + original + '?_d=secret')).text()
  const [header, caption, gallery, stats] = discord(html, 0xfe2c55)
  assert.equal(header.content, '## [Scout](' + original + ')\n-# @scout2015 · TikTok · <t:1564234358:R>')
  assert.equal(caption.content, 'Guess the name')
  assert.deepEqual(gallery.items, [{ media: { url: cover }, description: 'Video by @scout2015' }])
  assert.equal(stats.content, '-# 35.5K likes · 5.6K comments · 1 share · 669 bookmarks · 161.5K views')
  assert.doesNotMatch(html, /secret|\.mp4/)
  assert.equal(await (await request('/tt/scout2015/' + id)).text(), html)
  const slack = await (await request('/tt/' + id, slackbot)).text()
  assert.match(slack, /og:site_name" content="@scout2015 · TikTok"/)
  assert.match(slack, /og:title" content="Guess the name"/)
  assert.deepEqual(request.calls.map(url => url.href), ['https://www.tiktok.com/@/video/' + id])
})

test('a TikTok photo post stays within the Discord limit', async t => {
  const images = Array.from({ length: 35 }, (_, i) => ({
    imageURL: { urlList: ['https://p16-common-sign.tiktokcdn-eu.com/' + i + '.jpeg?' + 's'.repeat(240)] },
    imageWidth: 1290, imageHeight: 824
  }))
  const request = worker(t, () => tiktokPage({
    id: '7553302113757990166', desc: '', author: { uniqueId: 'hullcity', nickname: 'hullcity' }, imagePost: { images }
  }))
  const path = '/tt/hullcity/photo/7553302113757990166'
  const parts = discord(await (await request(path)).text())
  const gallery = parts.find(part => part.type === 12)
  assert.ok(gallery.items.length >= 5)
  assert.match(gallery.items[0].media.url, /\/0\.jpeg/)
  assert.ok(parts.some(part => part.content ===
    '[View all 35 items](https://www.tiktok.com/@hullcity/photo/7553302113757990166)'))
})

test('an unavailable TikTok post opens the original', async t => {
  const request = worker(t, () => tiktokPage(undefined, 10204))
  const response = await request('/tt/scout2015/123')
  assert.equal(response.status, 307)
  assert.equal(response.headers.get('Location'), 'https://www.tiktok.com/@scout2015/video/123')
  assert.equal(response.headers.get('Cache-Control'), 'no-store')
})

test('unavailable app redirects are never cached', async t => {
  const request = worker(t, url => {
    const code = url.pathname.split('/').pop()
    return code === 'offline' ? Response.error() : new Response(null, { status: Number(code) })
  })
  for (const prefix of ['on.soundcloud.com/', 'www.reddit.com/r/comics/s/', 'vm.tiktok.com/']) {
    for (const code of [200, 302, 403, 404, 408, 429, 500, 'offline']) {
      const body = prefix + code
      const invalid = [200, 302, 404].includes(code)
      const post = await request('/link', { method: 'POST', body })
      const get = await request('/' + body)
      assert.equal(post.status, invalid ? 400 : 503)
      assert.equal(get.status, invalid ? 404 : 503)
      if (!invalid) {
        assert.equal(post.headers.get('Cache-Control'), 'no-store')
        assert.equal(get.headers.get('Cache-Control'), 'no-store')
      }
    }
  }
})

test('Reddit previews share oEmbed data by post ID and fall back to the clean post', async t => {
  const request = worker(t, url => {
    if (url.pathname === '/r/comics/s/TjDGhcl22d') {
      return new Response(null, { status: 301, headers: { location: '/r/comics/comments/15iyszj/slug/?share_id=1' } })
    }
    assert.equal(url.origin + url.pathname, 'https://www.reddit.com/oembed')
    const [, id] = url.searchParams.get('url').match(/^https:\/\/www\.reddit\.com\/r\/all\/comments\/(\w+)\/$/)
    if (['403', '500'].includes(id)) return new Response(null, { status: Number(id) })
    const sub = id === '173399' ? 'Physics' : 'comics'
    return Response.json({
      title: 'Post ' + id,
      html: '<a href="https://www.reddit.com/r/' + sub + '/comments/' + id + '/slug/">post</a>'
    })
  })
  for (const [path, sub, id] of [
    ['/rd/173399', 'Physics', '173399'],
    ['/www.reddit.com/r/comics/s/TjDGhcl22d', 'comics', '15iyszj'],
    ['/rd/15iyszj', 'comics', '15iyszj']
  ]) {
    for (const agent of ['Discordbot', 'Slackbot', 'TelegramBot']) {
      const response = await request(path, { headers: { 'User-Agent': agent } })
      assert.equal(response.status, 200)
      const html = await response.text()
      assert.ok(html.includes('r/' + sub))
      assert.ok(html.includes('Post ' + id))
      assert.doesNotMatch(html, /share_id|r\/all|\/slug\//)
      if (agent === 'Discordbot') assert.equal(discord(html)[1].content, 'Post ' + id)
      if (agent === 'Slackbot') assert.ok(html.includes('r/' + sub + ' · Reddit'))
    }
  }
  assert.equal(request.calls.filter(url => url.pathname === '/oembed').length, 2)
  for (const id of ['403', '500']) {
    const fallback = await request('/rd/' + id + '?utm_source=x')
    assert.equal(fallback.status, 307)
    assert.equal(fallback.headers.get('Location'), 'https://www.reddit.com/comments/' + id)
  }
})

test('Reddit comment permalinks keep the author and verify the referenced comment', async t => {
  const request = worker(t, url => {
    if (url.pathname === '/r/rust/s/share') return Response.redirect('https://www.reddit.com/r/rust/comments/123/slug/abc/')
    assert.equal(url.origin + url.pathname, 'https://www.reddit.com/oembed')
    return Response.json({
      author_name: 'Guest',
      title: 'The discussion',
      html: '<a href="https://www.reddit.com/r/rust/comments/123/comment/abc/">Comment</a><a href="https://www.reddit.com/r/rust/comments/123/slug/">thread</a>'
    })
  })
  const path = '/rd/123/comment/abc'
  const href = 'https://www.reddit.com/comments/123/comment/abc'
  await visit(request, path, href)
  assert.equal(request.calls.length, 0)
  const parts = discord(await (await request('/www.reddit.com/r/rust/s/share')).text())
  assert.ok(parts[0].content.includes('[Comment by u/Guest in r/rust](' + href + ')'))
  assert.equal(parts[1].content, 'The discussion')
  assert.equal(request.calls.at(-1).searchParams.get('url'), 'https://www.reddit.com/r/all/comments/123/comment/abc/')
  const mismatch = await request('/rd/123/comment/xyz')
  assert.equal(mismatch.headers.get('Location'), 'https://www.reddit.com/comments/123/comment/xyz')
})

test('SoundCloud previews share oEmbed data across app links and chat clients', async t => {
  const target = 'https://soundcloud.com/excision/robokitty'
  const request = worker(t, url => {
    if (url.hostname === 'on.soundcloud.com') {
      return Response.redirect((url.pathname === '/missing' ? target + '-missing' : target) + '?si=x')
    }
    if (url.href === target || url.href === target + '-missing') return new Response(null, { status: 503 })
    assert.equal(url.origin + url.pathname, 'https://soundcloud.com/oembed')
    assert.equal(url.searchParams.get('format'), 'json')
    if (url.searchParams.get('url') === target + '-missing') return new Response(null, { status: 500 })
    assert.equal(url.searchParams.get('url'), target)
    return Response.json({
      title: 'RoboKitty by Excision', author_name: 'Excision',
      description: '<p>New&nbsp;<b>release</b></p><script>hidden</script>',
      thumbnail_url: 'https://i1.sndcdn.com/art.jpg'
    })
  })
  for (const path of ['/on.soundcloud.com/Track', '/sc/excision/robokitty']) {
    for (const agent of ['Discordbot', 'Slackbot', 'TelegramBot']) {
      const response = await request(path, { headers: { 'User-Agent': agent } })
      assert.equal(response.status, 200)
      const html = await response.text()
      assert.match(html, /og:image" content="https:\/\/i1\.sndcdn\.com\/art.jpg"/)
      assert.match(html, /New release/)
      assert.match(html, /#ff5500/)
      assert.doesNotMatch(html, /RoboKitty by Excision|hidden|si=x/)
      assert.match(html, /og:title" content="RoboKitty"/)
      assert.match(html, /Excision · SoundCloud/)
      if (agent === 'Discordbot') assert.ok(discord(html)[0].content.startsWith('## [RoboKitty]('))
    }
  }
  assert.equal(request.calls.filter(url => url.pathname === '/oembed').length, 1)
  const fallback = await request('/on.soundcloud.com/missing')
  assert.equal(fallback.status, 307)
  assert.equal(fallback.headers.get('Location'), target + '-missing')
})

test('SoundCloud adds public album details and preserves moments per link', async t => {
  const request = worker(t, url => {
    const album = url.href.includes('soulhack')
    if (url.pathname === '/oembed') return Response.json({
      author_name: album ? 'Forss' : 'Excision',
      title: album ? 'Soulhack by Forss' : 'Excision & Downlink - Robo Kitty by Excision',
      description: 'Promo http://example.org/',
      thumbnail_url: 'https://i1.sndcdn.com/art.jpg'
    })
    const item = {
      hydratable: album ? 'playlist' : 'sound',
      data: { sharing: 'public', permalink_url: url.href, ...(album
        ? { is_album: true, track_count: 11, duration: 3247119 }
        : { full_duration: 250432, duration: 30000 }) }
    }
    return new Response('<script>window.__sc_hydration = ' + JSON.stringify([item]) + ';</script>')
  })
  const track = '/sc/excision/robokitty'
  const timed = track + '?t=83'
  const target = 'https://soundcloud.com/excision/robokitty#t=1:23'
  await visit(request, timed, target)
  assert.equal(request.calls.length, 0)
  const result = await (await request(timed)).text()
  const parts = discord(result)
  assert.ok(parts[0].content.includes('## [Robo Kitty](' + target + ')'))
  assert.match(parts[0].content, /Excision & Downlink · Track · 4:10 · From 1:23/)
  assert.doesNotMatch(result, /Promo/)
  assert.equal(parts[1].items[0].media.url, 'https://i1.sndcdn.com/art.jpg')
  assert.doesNotMatch(await (await request(track)).text(), /1:23/)
  assert.equal(request.calls.length, 2)
  const album = discord(await (await request('/sc/forss/sets/soulhack')).text())
  assert.match(album[0].content, /Forss · Album · 11 tracks · 54:07/)
})

test('SoundCloud shows plays, credits and release facts without losing artwork or the shared moment', async t => {
  const request = worker(t, url => {
    if (url.pathname === '/oembed') return Response.json({
      title: 'Robo Kitty by Excision', author_name: 'Excision',
      description: 'From the new album.\n\nBuy it https://example.com/buy',
      thumbnail_url: 'https://i1.sndcdn.com/cover.jpg'
    })
    return new Response('<script>window.__sc_hydration = ' + JSON.stringify([{ hydratable: 'sound', data: {
      sharing: 'public', permalink_url: url.href, full_duration: 250432, duration: 30000,
      genre: 'Dubstep', label_name: 'Test Recordings', display_date: '2018-03-15T00:00:00Z',
      release_date: '2015-02-03T00:00:00Z', playback_count: 1405540, likes_count: 32875,
      comment_count: 404, reposts_count: 3756, user: { username: 'Excision', permalink_url: 'https://soundcloud.com/excision', followers_count: 618525 },
      publisher_metadata: { album_title: 'Codename X', explicit: true, writer_composer: 'J. Abel' }
    }}]) + ';</script>')
  })
  const path = '/sc/excision/robokitty?t=83'
  const html = await (await request(path)).text()
  const parts = discord(html)
  const text = parts.map(p => p.content).join('\n')
  for (const field of ['Track · 4:10 · From 1:23', 'Codename X', 'Dubstep', 'Explicit', 'Test Recordings',
    'Released 3 Feb 2015', 'J. Abel', '1.4M plays', '32.9K likes', '404 comments', '3.8K reposts',
    '[Excision](https://soundcloud.com/excision)', '618.5K followers', 'From the new album.']) {
    assert.ok(text.includes(field), field + ' missing from ' + text)
  }
  assert.doesNotMatch(html, /example.com|Buy it|2018|0:30/)
  assert.equal(parts.find(p => p.items).items[0].media.url, 'https://i1.sndcdn.com/cover.jpg')
  const preview = await (await request('/preview', { method: 'POST', body: path })).json()
  assert.deepEqual(preview.component.components, parts)
  assert.equal(preview.discord_message, [
    '**Excision** · 4:10 · Timestamp 1:23 · From Codename X · Dubstep · Explicit',
    '-# Released 3 Feb 2015 · Test Recordings · Written by J. Abel',
    '1.4M plays · 32.9K likes · 3.8K reposts · 404 comments',
    'https://soundcloud.com/excision/robokitty#t=1:23'
  ].join('\n'))
  assert.doesNotMatch(html, /discord_message/)
  const slack = await (await request('/sc/excision/robokitty', slackbot)).text()
  assert.match(slack, /Codename X/)
  assert.match(slack, /1.4M plays/)
  assert.doesNotMatch(slack, /From 1:23/)
  assert.match(html, /1,405,540 plays/)
  assert.equal(request.calls.length, 2)
})

test('a SoundCloud message cannot add mentions, markup or another playable link', async t => {
  const request = worker(t, url => {
    if (url.pathname === '/oembed') return Response.json({
      title: 'Song', author_name: 'DJ **@everyone** <@1234> discord.gg/example'
    })
    return new Response('<script>window.__sc_hydration = ' + JSON.stringify([{ hydratable: 'sound', data: {
      sharing: 'public', permalink_url: url.href, genre: '@here', label_name: 'Label [test]',
      likes_count: 1
    }}]) + ';</script>')
  })
  const { discord_message: message } = await (await request('/preview', { method: 'POST', body: '/sc/dj/song' })).json()
  assert.doesNotMatch(message, /@|<|>|discord\.gg|Label \[test\]/)
  assert.match(message, /1 like\nhttps:\/\/soundcloud\.com\/dj\/song$/)
})

test('SoundCloud messages drop linked credits without dropping names with slashes', async t => {
  const request = worker(t, url => {
    if (url.pathname === '/oembed') return Response.json({ title: 'Song', author_name: 'AC/DC.' })
    return new Response('<script>window.__sc_hydration = ' + JSON.stringify([{ hydratable: 'sound', data: {
      sharing: 'public', permalink_url: url.href, genre: 'House', label_name: 'www.example.org',
      display_date: '2021-08-03T00:00:00Z',
      publisher_metadata: { album_title: 'example.org/release', writer_composer: 'discord.gg/invite' }
    }}]) + ';</script>')
  })
  const { discord_message } = await (await request('/preview', { method: 'POST', body: '/sc/dj/song' })).json()
  assert.equal(discord_message, '**AC/DC.** · House\n-# Posted 3 Aug 2021\nhttps://soundcloud.com/dj/song')
})

test('SoundCloud tracklists link public songs in order, keep original numbering and use the first available cover', async t => {
  const request = worker(t, url => {
    if (url.pathname === '/oembed') return Response.json({
      title: 'Night radio by DJ', author_name: 'DJ', thumbnail_url: 'https://soundcloud.com/images/fb_placeholder.png'
    })
    const song = (title, path, extra) => ({ title, permalink_url: 'https://soundcloud.com/' + path,
      sharing: 'public', full_duration: 215253, duration: 30000, ...extra })
    return new Response('<script>window.__sc_hydration = ' + JSON.stringify([{ hydratable: 'playlist', data: {
      permalink_url: url.href, sharing: 'public', genre: 'House', track_count: 17, likes_count: 1,
      reposts_count: 0, display_date: '2021-08-03T00:00:00Z', tracks: [
        song('Private', 'other/hidden', { sharing: 'private', artwork_url: 'https://i1.sndcdn.com/hidden.jpg' }),
        song('Night Sky', 'sam/night-sky', { artwork_url: 'https://i1.sndcdn.com/artworks-123-large.jpg', user: { username: 'Sam' } }),
        { id: 789 }, song('Leak', 'sam/private?secret_token=SHHH'),
        song('Sunset [VIP]', 'dj/sunset'), song('Wrong', 'dj/sets/mix')
      ]
    }}]) + ';</script>')
  })
  const path = '/sc/dj/sets/night-radio'
  const html = await (await request(path)).text()
  const parts = discord(html)
  const text = parts.map(p => p.content).join('\n')
  assert.match(text, /02 .*Night Sky.*https:\/\/soundcloud.com\/sam\/night-sky.*Sam.*3:35/)
  assert.ok(text.includes('Sunset \\[VIP\\]'))
  assert.match(text, /All 17 tracks/)
  assert.match(text, /1 like · 0 reposts/)
  assert.match(text, /Posted 3 Aug 2021/)
  assert.doesNotMatch(html, /Private|hidden|SHHH|Leak|Wrong|plays|comments/)
  assert.equal(parts.find(p => p.items).items[0].media.url, 'https://i1.sndcdn.com/artworks-123-t500x500.jpg')
  assert.equal((await (await request('/preview', { method: 'POST', body: path })).json()).discord_message, undefined)
  assert.match(await (await request(path, slackbot)).text(), /Night Sky/)
  assert.equal(request.calls.length, 2)
})

test('a SoundCloud set drops complete rows before its cover, counters or translated caption', async t => {
  const request = worker(t, url => {
    if (url.hostname === 'translate.googleapis.com') {
      assert.equal(url.searchParams.get('q'), 'My latest set')
      return Response.json([[['Mitt senaste set']]])
    }
    if (url.pathname === '/oembed') return Response.json({
      title: 'The Set by Dee', author_name: 'Dee', description: 'My latest set',
      thumbnail_url: 'https://i1.sndcdn.com/art.jpg'
    })
    const tracks = Array.from({ length: 5 }, (_, i) => ({
      title: 'Song ' + (i + 1) + ' <'.repeat(35), sharing: 'public', duration: 183000,
      permalink_url: 'https://soundcloud.com/' + 'a'.repeat(232) + '/' + 'b'.repeat(232) + i,
    }))
    return new Response('window.__sc_hydration = ' + JSON.stringify([{ hydratable: 'playlist', data: {
      sharing: 'public', permalink_url: url.href, track_count: 5, likes_count: 100, tracks
    }}]) + ';</script>')
  })
  const parts = discord(await (await request('/sv/sc/dee/sets/list')).text())
  const text = parts.map(p => p.content).join('\n')
  assert.match(text, /Mitt senaste set/)
  assert.match(text, /Song 1/)
  assert.doesNotMatch(text, /Song 5/)
  assert.match(text, /All 5 tracks/)
  assert.match(text, /100 likes/)
  assert.equal((text.match(/Song /g) ?? []).length, (text.match(/3:03/g) ?? []).length)
  assert.equal(parts.find(p => p.items).items[0].media.url, 'https://i1.sndcdn.com/art.jpg')
})

test('a long non-Latin track title keeps its public link and fallback artwork', async t => {
  const request = worker(t, url => {
    if (url.pathname === '/oembed') return Response.json({ title: 'Midnight set' })
    const data = {
      sharing: 'public', permalink_url: url.href,
      created_at: '2026-09-12T01:19:32Z', display_date: '2026-09-24T23:39:22Z',
      tracks: [{ title: '夜空'.repeat(43), sharing: 'public',
        permalink_url: 'https://soundcloud.com/aya/night', artwork_url: 'https://i1.sndcdn.com/night.jpg' }]
    }
    return new Response('window.__sc_hydration = ' + JSON.stringify([{ hydratable: 'playlist', data }]) + ';</script>')
  })
  const parts = discord(await (await request('/sc/aya/sets/midnight')).text())
  const text = parts.map(p => p.content).join('\n')
  assert.match(text, /Posted 24 Sep 2026/)
  assert.match(text, /夜空.*…/)
  assert.ok(text.includes('https://soundcloud.com/aya/night'))
  assert.equal(parts.find(p => p.items).items[0].media.url, 'https://i1.sndcdn.com/night.jpg')
})

function widgetMode(t, mode) {
  const previous = process.env.NODE_ENV
  process.env.NODE_ENV = mode
  t.after(() => {
    if (previous === undefined) delete process.env.NODE_ENV
    else process.env.NODE_ENV = previous
  })
}

test('the private X worker only launches the official widget and closes every browser', async t => {
  const { default: widget } = await import('../widget/index.js')
  const { default: puppeteer } = await import('@cloudflare/puppeteer')
  const endpoint = 'https://platform.twitter.com/embed/Tweet.html?id=20'
  let allowed = false
  let tweet = { id_str: '20', text: 'Hello' }
  widgetMode(t, 'development')
  const missing = t.mock.fn(async () => { throw Error('The RPC receiver does not implement the method "script".') })
  const env = { BROWSER: new Proxy({}, { get: () => missing }), LAUNCHES: { limit: async () => ({ success: allowed }) } }
  const tasks = []
  const ctx = { waitUntil: promise => tasks.push(promise) }
  const fetch = url => widget.fetch(new Request(url), env, ctx)
  const close = t.mock.fn(async () => {})
  const launch = t.mock.method(puppeteer, 'launch', async (binding, { guardrails }) => {
    assert.equal(binding, env.BROWSER)
    assert.deepEqual(guardrails.allowedDomains, ['platform.twitter.com', 'cdn.syndication.twimg.com', 'abs.twimg.com'])
    return {
      close,
      newPage: async () => ({
        goto: async url => {
          assert.equal(url, endpoint)
          return { ok: () => true }
        },
        waitForResponse: async match => {
          assert.equal(match({ url: () => 'https://example.org/tweet-result?id=20' }), false)
          assert.equal(match({ url: () => 'https://cdn.syndication.twimg.com/tweet-result?id=20' }), true)
          return { ok: () => true, json: async () => tweet }
        }
      })
    }
  })
  for (const url of [endpoint + '&url=https://example.org', endpoint + 'a', 'https://example.org/?id=20']) {
    assert.equal((await fetch(url)).status, 400)
  }
  assert.equal((await fetch(endpoint)).status, 429)
  assert.equal(launch.mock.callCount(), 0)
  allowed = true
  assert.deepEqual(await (await fetch(endpoint)).json(), tweet)
  tweet = { id_str: '21' }
  assert.equal((await fetch(endpoint)).status, 404)
  tweet = { id_str: '20', user: { protected: true } }
  assert.equal((await fetch(endpoint)).status, 404)
  await Promise.all(tasks)
  assert.equal(close.mock.callCount(), 3)
  assert.equal(missing.mock.callCount(), 0)
})

function scriptedWidget(t, widget, script) {
  t.mock.method(globalThis, 'fetch', async () => new Response(null, { status: 503 }))
  widgetMode(t, 'production')
  const tasks = []
  const closed = []
  const ctx = { waitUntil: p => tasks.push(p) }
  const env = {
    LAUNCHES: { limit: async () => ({ success: true }) },
    STATELESS: { limit: async () => ({ success: true }) },
    BROWSER: { script, closeSession: async id => { closed.push(id) } }
  }
  const fetch = () => widget.fetch(new Request('https://platform.twitter.com/embed/Tweet.html?id=20'), env, ctx)
  return { env, closed, fetch, tasks }
}

test('a shared cache outage still allows the direct X widget to answer', async t => {
  const { default: widget } = await import('../widget/index.js')
  const tweet = { id_str: '20', user: { screen_name: 'jack' }, text: 'Hello' }
  const { env, fetch } = scriptedWidget(t, widget, async () =>
    Response.json({ result: { body: JSON.stringify(tweet) } }))
  env.POSTS = { getByName: () => ({ fetch: async () => { throw Error('Unavailable') } }) }
  assert.deepEqual(await (await fetch()).json(), tweet)
})

test('the browser script only loads the X widget and returns its completed data response', async t => {
  const { default: widget } = await import('../widget/index.js')
  const { runInNewContext } = require('node:vm')
  const tweet = { id_str: '20', user: { screen_name: 'jack' }, text: 'Hello' }
  const actions = []
  const events = {}
  let redirected = false
  const script = async code => {
    const result = await runInNewContext(code, { URL })({
      on: (name, fn) => { events[name] = fn },
      send: async (method, params) => {
        if (method === 'Page.navigate') {
          assert.equal(params.url, 'https://platform.twitter.com/embed/Tweet.html?id=20')
          events['Network.requestWillBeSent']({ requestId: 'page', request: { url: params.url } })
          if (redirected) {
            const url = 'https://platform.twitter.com/embed/denied'
            events['Network.requestWillBeSent']({ requestId: 'page', request: { url }, redirectResponse: { status: 302 } })
            events['Network.responseReceived']({ requestId: 'page', response: { url, status: 403 } })
            return {}
          }
          for (const url of [params.url, 'http://abs.twimg.com/a', 'https://platform.twitter.com.example.org']) {
            events['Fetch.requestPaused']({ requestId: 'page', request: { url } })
          }
          events['Network.responseReceived']({
            requestId: 'iframe', type: 'Document', response: { status: 403, url: 'https://abs.twimg.com/frame' }
          })
          events['Network.loadingFailed']({ requestId: 'other-frame', type: 'Document' })
          for (const host of ['example.org', 'cdn.syndication.twimg.com']) {
            const response = { status: 200, url: 'https://' + host + '/tweet-result?id=20' }
            events['Network.responseReceived']({ requestId: host, response })
            events['Network.loadingFinished']({ requestId: host })
          }
          return {}
        }
        if (method === 'Network.getResponseBody') {
          assert.equal(params.requestId, 'cdn.syndication.twimg.com')
          return { body: JSON.stringify(tweet) }
        }
        actions.push(method)
      }
    })
    return Response.json({ result }, { headers: { 'cf-browser-session-id': 'first' } })
  }
  const { fetch, closed } = scriptedWidget(t, widget, script)
  assert.deepEqual(await (await fetch()).json(), tweet)
  assert.deepEqual(actions, ['Network.enable', 'Fetch.enable', 'Fetch.continueRequest', 'Fetch.failRequest', 'Fetch.failRequest'])
  assert.deepEqual(closed, ['first'])
  redirected = true
  assert.equal((await fetch()).status, 403)
})

test('the X widget retries transient errors and empty results but respects X access decisions', async t => {
  const { default: widget } = await import('../widget/index.js')
  const tweet = { id_str: '20', user: { screen_name: 'sam' }, text: '🌊' }
  const calls = []
  let first
  const { fetch, env } = scriptedWidget(t, widget, async (code, options) => {
    calls.push(options.browser || 'chromium')
    if (!options.browser) return Response.json({ result: first })
    return Response.json({ result: { body: Buffer.from(JSON.stringify(tweet)).toString('base64'), base64Encoded: true } })
  })
  for (first of [{ status: 503 }, { body: 'invalid' }, { body: JSON.stringify({ ...tweet, id_str: '21' }) },
    { body: JSON.stringify({ ...tweet, text: '' }) }, { body: JSON.stringify({ ...tweet, user: { screen_name: 'i' } }) }]) {
    assert.deepEqual(await (await fetch()).json(), tweet)
    assert.deepEqual(calls.splice(0), ['chromium', 'kitesurf'])
  }
  for (const status of [403, 404, 429]) {
    first = { status }
    assert.equal((await fetch()).status, status)
  }
  first = { body: JSON.stringify({ ...tweet, user: { protected: true } }) }
  assert.equal((await fetch()).status, 404)
  first = { body: JSON.stringify({ __typename: 'TweetTombstone' }) }
  assert.equal((await fetch()).status, 404)
  assert.deepEqual(calls.splice(0), Array(5).fill('chromium'))
  env.LAUNCHES.limit = async () => ({ success: false })
  assert.deepEqual(await (await fetch()).json(), tweet)
  env.STATELESS.limit = env.LAUNCHES.limit
  assert.equal((await fetch()).status, 502)
  assert.deepEqual(calls, ['kitesurf'])
})

test('concurrent X requests share a stalled lookup, its backup and cleanup', { timeout: 3000 }, async t => {
  const { default: widget } = await import('../widget/index.js')
  const tweet = { id_str: '20', user: { screen_name: 'sam' }, text: 'Video' }
  const calls = []
  const primary = Promise.withResolvers()
  const { fetch, closed, tasks } = scriptedWidget(t, widget, async (code, options) => {
    calls.push(options.browser || 'chromium')
    if (!options.browser) return primary.promise
    return Response.json({ result: { body: JSON.stringify(tweet) } })
  })
  const responses = await Promise.all([fetch(), fetch()])
  for (const response of responses) assert.deepEqual(await response.json(), tweet)
  assert.deepEqual(calls, ['chromium', 'kitesurf'])
  primary.resolve(new Response(null, { status: 502, headers: { 'cf-browser-session-id': 'late' } }))
  await Promise.all(tasks)
  assert.deepEqual(closed, ['late'])
})

test('a stuck browser acquisition expires and the next X request starts fresh', { timeout: 1500 }, async t => {
  const { default: widget } = await import('../widget/index.js')
  t.mock.timers.enable({ apis: ['setTimeout'] })
  let started = false
  const stalled = Promise.withResolvers()
  const { fetch, closed, tasks } = scriptedWidget(t, widget, async (code, options) => {
    if (options.browser) return new Response(null, { status: 503 })
    if (!started) {
      started = true
      return stalled.promise
    }
    const tweet = { id_str: '20', user: { screen_name: 'sam' }, text: 'Recovered' }
    return Response.json({ result: { body: JSON.stringify(tweet) } })
  })
  const first = fetch()
  await new Promise(setImmediate)
  t.mock.timers.tick(1300)
  await new Promise(setImmediate)
  t.mock.timers.tick(3700)
  assert.equal((await first).status, 504)
  assert.equal((await (await fetch()).json()).text, 'Recovered')
  stalled.resolve(new Response(null, { status: 502, headers: { 'cf-browser-session-id': 'expired' } }))
  await Promise.all(tasks)
  assert.deepEqual(closed, ['expired'])
})

function widgetCaches(t) {
  const previous = globalThis.caches
  const responses = new Map()
  globalThis.caches = { open: async () => ({
    match: async key => responses.get(key)?.clone(),
    put: async (key, response) => { responses.set(key, response) }
  }) }
  t.after(() => {
    if (previous === undefined) delete globalThis.caches
    else globalThis.caches = previous
  })
  return responses
}

const clipPath = '/media/x/amplify_video/42/abcdefghijklmnop.mp4'
const clipRoot = '/amplify_video/42/'
const master = '#EXTM3U\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="sound",URI="' + clipRoot + 'pl/audio.m3u8"\n' +
  '#EXT-X-STREAM-INF:AVERAGE-BANDWIDTH=200000,RESOLUTION=1280x720,CODECS="mp4a.40.2,avc1.64001f",AUDIO="sound"\n' +
  clipRoot + 'pl/video.m3u8'
const clipTrack = path => '#EXTM3U\n#EXT-X-MAP:URI="' + clipRoot + path + '/init.mp4"\n#EXTINF:0.5,\n' +
  clipRoot + path + '/part.m4s\n#EXT-X-ENDLIST'
const clipData = {
  posterImage: 'https://pbs.twimg.com/thumb.jpg',
  track: {
    contentId: '42', durationMs: 500, mediaAvailability: { status: 'available' },
    playbackUrl: 'https://video.twimg.com/amplify_video/42/pl/abcdefghijklmnop.m3u8?v=123'
  }
}

test('X uses public quote and player data when both widgets fail, then rechecks the attachment', async t => {
  const { default: widget } = await import('../widget/index.js')
  const cache = widgetCaches(t)
  const { runInNewContext } = require('node:vm')
  let players = 0
  const { env, tasks } = scriptedWidget(t, widget, async code => {
    players++
    const events = {}
    const result = await runInNewContext(code, { URL })({
      on: (name, fn) => { events[name] = fn },
      send: async (method, params) => {
        if (method === 'Page.navigate') {
          assert.equal(params.url, 'https://x.com/i/videos/tweet/21')
          const response = { status: 200, url: 'https://api.twitter.com/1.1/videos/tweet/config/21.json' }
          for (const type of ['Preflight', 'XHR']) {
            events['Network.responseReceived']({ type, requestId: type, response })
            events['Network.loadingFinished']({ requestId: type })
          }
          return {}
        }
        if (method === 'Network.getResponseBody') {
          assert.equal(params.requestId, 'XHR')
          return { body: JSON.stringify(clipData) }
        }
      }
    })
    return Response.json({ result })
  })
  env.LAUNCHES = env.STATELESS = { limit: async () => ({ success: false }) }
  env.PLAYERS = { limit: async () => ({ success: true }) }
  const sources = new Map([
    ['https://publish.x.com/oembed?url=https://x.com/i/status/20&omit_script=1', JSON.stringify({
      url: 'https://x.com/sam/status/20', html: '<p lang="en">Here&#39;s a quote <a href="https://t.co/a">https://t.co/a</a></p>'
    })],
    ['https://t.co/a', 'https://twitter.com/test/status/21'],
    ['https://publish.x.com/oembed?url=https://x.com/i/status/21&omit_script=1', JSON.stringify({
      url: 'https://x.com/test/status/21', html: '<p>Watch<br>this <a href="https://t.co/b">pic.twitter.com/b</a></p>'
    })],
    ['https://t.co/b', 'https://x.com/test/status/21/video/1'],
    ['https://video.twimg.com' + clipRoot + 'pl/abcdefghijklmnop.m3u8', master],
    ['https://video.twimg.com' + clipRoot + 'pl/video.m3u8', clipTrack('vid/avc1')],
    ['https://video.twimg.com' + clipRoot + 'pl/audio.m3u8', clipTrack('aud/mp4a')]
  ])
  globalThis.fetch.mock.mockImplementation(async (url, opts) => {
    assert.equal(opts.redirect, 'manual')
    const body = sources.get(url)
    assert.ok(body, url)
    return url.startsWith('https://t.co/') ? Response.redirect(body, 301) : new Response(body)
  })
  const request = worker(t, url => widget.fetch(new Request(url), env, { waitUntil: p => tasks.push(p) }))
  const html = await (await request('/x/20')).text()
  const [, text, quote, gallery] = discord(html)
  assert.equal(text.content, "Here's a quote")
  assert.ok(quote.content.includes('Watch\nthis'))
  assert.equal(gallery.items[0].media.url, origin + clipPath)
  assert.ok(html.includes('property="og:video" content="' + origin + clipPath + '"'))
  await Promise.all(tasks)
  const saved = cache.get('https://x.com/i/status/21')
  assert.equal(saved.headers.get('Cache-Control'), 'max-age=1800')
  assert.equal(await (await request('/x/sam/20')).text(), html)
  assert.equal(players, 1)
  assert.equal(cache.get('https://x.com/i/status/21'), saved)
  sources.set('https://t.co/a', 'https://example.org/test/status/21')
  const changed = await (await request('/x/20')).text()
  assert.doesNotMatch(changed, /\/media\/x|Watch/)
  assert.match(changed, /https:\/\/t\.co\/a/)
  assert.deepEqual(request.calls.map(url => url.host), [
    'platform.twitter.com', 'platform.twitter.com', 'platform.twitter.com', 'x.com'
  ])
  assert.equal(request.calls.at(-1).pathname, '/sam/status/20')
  assert.equal(globalThis.fetch.mock.calls.some(c => c.arguments[0].includes('example.org')), false)
})

test('X only reuses verified public attachments for the same post, author and media link', async t => {
  widgetCaches(t)
  const { remember, recover } = await import('../widget/recovery.js')
  const mediaDetails = [{ url: 'https://t.co/b', media_url_https: 'https://pbs.twimg.com/o.jpg' }]
  await remember({ id_str: '20', user: { screen_name: 'sam' }, mediaDetails })
  await remember({ id_str: '20', user: { screen_name: 'sam' }, mediaDetails: [{
    ...mediaDetails[0], type: 'video', video_info: { variants: [{ content_type: 'application/x-mpegURL', url: 'https://video.twimg.com/o.m3u8' }] }
  }] })
  let url = 'https://x.com/sam/status/20'
  let link = 'b'
  t.mock.method(globalThis, 'fetch', async address => address.startsWith('https://t.co/')
    ? new Response(null, { status: 404 })
    : Response.json({ url, html: '<p>Post <a href="https://t.co/' + link + '">pic.twitter.com/b</a></p>' }))
  const read = () => recover('20', new AbortController().signal, null, () => {})
  assert.deepEqual((await read()).mediaDetails, mediaDetails)
  link = 'a'
  assert.equal((await read()).mediaDetails, undefined)
  link = 'b'
  url = 'https://x.com/other/status/20'
  assert.equal((await read()).mediaDetails, undefined)
  url = 'https://x.com/sam/status/21'
  assert.equal(await read(), undefined)
})

test('a cached X video cannot displace a slow widget with counts', async t => {
  const { default: widget } = await import('../widget/index.js')
  const { remember } = await import('../widget/recovery.js')
  t.mock.timers.enable({ apis: ['setTimeout'] })
  widgetCaches(t)
  const tweet = {
    id_str: '20', user: { screen_name: 'sam' }, text: 'Clip', favorite_count: 5,
    mediaDetails: [{ url: 'https://t.co/a', media_url_https: 'https://pbs.twimg.com/clip.jpg',
      video_info: { variants: [{ content_type: 'video/mp4', url: 'https://video.twimg.com/clip.mp4' }] } }]
  }
  await remember(tweet)
  tweet.mediaDetails[0].video_info.variants = [
    { content_type: 'application/x-mpegURL', url: 'https://video.twimg.com/clip.m3u8' }
  ]
  const primary = Promise.withResolvers()
  const { fetch, tasks } = scriptedWidget(t, widget, async (_, options) =>
    options.browser ? new Response(null, { status: 503 }) : primary.promise)
  globalThis.fetch.mock.mockImplementation(async () => Response.json({
    url: 'https://x.com/sam/status/20', html: '<p>Clip <a href="https://t.co/a">pic.twitter.com/a</a></p>'
  }))
  const pending = fetch()
  await new Promise(setImmediate)
  t.mock.timers.tick(400)
  await new Promise(setImmediate)
  assert.equal(globalThis.fetch.mock.callCount(), 1)
  t.mock.timers.tick(900)
  await new Promise(setImmediate)
  t.mock.timers.tick(500)
  primary.resolve(Response.json({ result: { body: JSON.stringify(tweet) } }))
  const post = await (await pending).json()
  await Promise.all(tasks)
  assert.equal(globalThis.fetch.mock.callCount(), 1)
  assert.equal(post.favorite_count, 5)
  assert.equal(post.mediaDetails[0].video_info.variants[0].url, 'https://video.twimg.com/clip.mp4')
  assert.equal(post.recovered, undefined)
})

test('a stalled X player still leaves the verified post and still image before the site timeout', async t => {
  const { default: widget } = await import('../widget/index.js')
  t.mock.timers.enable({ apis: ['setTimeout'] })
  widgetCaches(t)
  const late = Promise.withResolvers()
  const started = Promise.withResolvers()
  const { env, fetch, tasks, closed } = scriptedWidget(t, widget, () => {
    started.resolve()
    return late.promise
  })
  env.LAUNCHES = env.STATELESS = { limit: async () => ({ success: false }) }
  env.PLAYERS = { limit: async () => ({ success: true }) }
  globalThis.fetch.mock.mockImplementation(async url => url === 'https://t.co/a'
    ? Response.redirect('https://x.com/sam/status/20/video/1', 301)
    : Response.json({ url: 'https://x.com/sam/status/20', html: '<p>Clip <a href="https://t.co/a">pic.twitter.com/a</a></p>' }))
  const pending = fetch()
  await started.promise
  t.mock.timers.tick(4700)
  const tweet = await (await pending).json()
  assert.equal(tweet.text, 'Clip https://t.co/a')
  assert.equal(tweet.mediaDetails[0].media_url_https, 'https://jf.x.com/images/media-preview/20')
  late.resolve(new Response(null, { status: 500, headers: { 'cf-browser-session-id': 'late-player' } }))
  await Promise.all(tasks)
  assert.deepEqual(closed, ['late-player'])
})

async function fragment(audio) {
  const { Output, Mp4OutputFormat, BufferTarget, EncodedAudioPacketSource, EncodedVideoPacketSource, EncodedPacket } =
    await import('mediabunny')
  const output = new Output({ format: new Mp4OutputFormat({ fastStart: 'fragmented' }), target: new BufferTarget() })
  const source = audio ? new EncodedAudioPacketSource('aac') : new EncodedVideoPacketSource('avc')
  if (audio) output.addAudioTrack(source)
  else output.addVideoTrack(source)
  const decoderConfig = audio
    ? { codec: 'mp4a.40.2', numberOfChannels: 1, sampleRate: 44100, description: Buffer.from('120856e500', 'hex') }
    : { codec: 'avc1.42c00a', codedWidth: 16, codedHeight: 16,
        description: Buffer.from('0142c00affe100156742c00ada7b011000000300100000030040f1226a01000468ce0fc8', 'hex') }
  await output.start()
  const data = Buffer.from(audio ? '00002007' : '0000000a6588843a2628000902e0', 'hex')
  await source.add(new EncodedPacket(data, 'key', 0, 0.5), { decoderConfig })
  await output.finalize()
  return Buffer.from(output.target.buffer)
}

test('X delivers one seekable MP4 from separate tracks and only accepts bounded same-video playlists', async t => {
  const { default: widget } = await import('../widget/index.js')
  const { Input, BufferSource, MP4 } = await import('mediabunny')
  const cache = widgetCaches(t)
  const video = await fragment(false)
  const audio = await fragment(true)
  let playlist = clipTrack('vid/avc1')
  const upstream = t.mock.method(globalThis, 'fetch', async (url, opts) => {
    assert.ok(url.startsWith('https://video.twimg.com' + clipRoot))
    assert.equal(opts.redirect, 'manual')
    if (url.endsWith('video.m3u8')) return new Response(playlist)
    if (url.endsWith('audio.m3u8')) return new Response(clipTrack('aud/mp4a'))
    if (url.endsWith('.m3u8')) return new Response(master)
    const bytes = url.includes('/aud/') ? audio : video
    const split = bytes.indexOf('moof') - 4
    return new Response(url.endsWith('.mp4') ? bytes.subarray(0, split) : bytes.subarray(split))
  })
  const tasks = []
  const env = { VIDEOS: { limit: async () => ({ success: true }) } }
  const read = (range, method = 'GET') => widget.fetch(new Request(origin + clipPath, {
    method, headers: range ? { Range: range } : {}
  }), env, { waitUntil: p => tasks.push(p) })
  const [whole, part] = await Promise.all([read(), read('bytes=4-7')])
  assert.equal(part.status, 206)
  assert.equal(await part.text(), 'ftyp')
  const file = await whole.arrayBuffer()
  const input = new Input({ formats: [MP4], source: new BufferSource(file) })
  assert.equal((await input.getVideoTracks()).length, 1)
  assert.equal((await input.getAudioTracks()).length, 1)
  await Promise.all(tasks)
  assert.equal((await read(null, 'HEAD')).headers.get('Content-Length'), String(file.byteLength))
  assert.equal((await read('bytes=-4')).headers.get('Content-Range'), 'bytes ' + (file.byteLength - 4) + '-' + (file.byteLength - 1) + '/' + file.byteLength)
  assert.equal((await read('bytes=999999-')).status, 416)
  assert.equal(upstream.mock.callCount(), 7)
  cache.clear()
  for (const bad of [playlist.replace('/42/vid', '/43/vid'), playlist.replace('#EXTINF', '#EXT-X-KEY:METHOD=AES-128\n#EXTINF'),
    playlist.replace('#EXT-X-ENDLIST', ''), playlist.replace(clipRoot, 'https://example.org/')]) {
    playlist = bad
    assert.equal((await read()).status, 502)
  }
  assert.equal(upstream.mock.callCount(), 15)
})

test('the X media route accepts only local video paths and forwards only the range', async t => {
  const request = worker(t, (url, headers) => {
    assert.equal(url.href, origin + clipPath)
    assert.equal(headers.get('Cookie'), null)
    assert.equal(headers.get('Range'), 'bytes=0-9')
    return new Response('1234567890', { status: 206 })
  })
  const file = await request(clipPath, { headers: { Cookie: 'skip=1', Range: 'bytes=0-9' } })
  assert.equal(file.status, 206)
  assert.equal(await file.text(), '1234567890')
  for (const path of [clipPath + '?url=x', clipPath.replace('42', 'a'), clipPath.replace('amplify_video', 'other')]) {
    assert.equal((await request(path)).status, 404)
  }
  assert.equal(request.calls.length, 1)
})

test('a failed widget navigation immediately falls back to the public X page', { timeout: 2000 }, async t => {
  const { default: widget } = await import('../widget/index.js')
  const { default: puppeteer } = await import('@cloudflare/puppeteer')
  const close = t.mock.fn(async () => {})
  t.mock.method(puppeteer, 'launch', async () => ({
    close,
    newPage: async () => ({
      goto: async () => ({ ok: () => false, status: () => 503 }),
      waitForResponse: async () => new Promise(() => {})
    })
  }))
  const env = { LAUNCHES: { limit: async () => ({ success: true }) } }
  const tasks = []
  const request = worker(t, url => {
    if (url.hostname === 'platform.twitter.com') {
      return widget.fetch(new Request(url), env, { waitUntil: p => tasks.push(p) })
    }
    if (url.pathname === '/i/status/20') return Response.redirect('https://x.com/sam/status/20', 307)
    return new Response('<meta property="og:url" content="https://x.com/sam/status/20"><meta property="og:description" content="Still readable">')
  })
  const [, body] = discord(await (await request('/x/20')).text())
  assert.equal(body.content, 'Still readable')
  await Promise.all(tasks)
  assert.equal(close.mock.callCount(), 1)
})

test('an incoming phone share survives loss of the service worker', async t => {
  const request = worker(t, () => assert.fail('receiving a share must not fetch it'))
  const url = 'HTTPS://soundcloud.com/excision/robokitty#t=1:23'
  const response = await request('/receive', {
    method: 'POST', body: new URLSearchParams({ text: 'Robo Kitty\n' + url })
  })
  assert.equal(response.status, 303)
  const target = new URL(response.headers.get('Location'), origin)
  assert.equal(target.origin, origin)
  assert.equal(target.pathname, '/')
  assert.equal(target.search, '')
  assert.equal(new URLSearchParams(target.hash.slice(1)).get('share'), url)
  const oversized = await request('/receive', { method: 'POST', body: 'text=' + 'x'.repeat(16384) })
  assert.equal(oversized.status, 303)
  assert.equal(oversized.headers.get('Location'), '/#share=')
})

test('the builder warms the same Discord card as a later crawler without changing redirects', async t => {
  const request = worker(t, () => Response.json({
    id_str: '123', user: { screen_name: 'alice' }, text: 'Hello', lang: 'en', edge_until: Date.now() + 300000
  }))
  const post = body => request('/preview', { method: 'POST', body })
  assert.equal((await request('/preview')).status, 405)
  assert.equal((await post('https://example.com/abc')).status, 400)
  assert.equal((await post('x'.repeat(5000))).status, 413)
  assert.equal(request.calls.length, 0)
  const response = await post('/en/x/123')
  assert.equal(response.status, 200)
  assert.equal(response.headers.get('Content-Type'), 'application/json')
  assert.equal(response.headers.get('Cache-Control'), 'no-store')
  const { component } = await response.json()
  assert.equal(component.type, 17)
  assert.deepEqual(discord(await (await request('/x/alice/123')).text()), component.components)
  await visit(request, '/en/x/123', 'https://x.com/i/status/123')
  assert.equal(request.calls.length, 1)
})

test('the builder never redirects to a provider for a missing preview', async t => {
  const request = worker(t, () => new Response(null, { status: 404 }))
  const response = await request('/preview', { method: 'POST', body: '/rd/123' })
  assert.equal(response.status, 404)
  assert.equal(response.headers.get('Location'), null)
})

test('X widget previews keep the shared author, counts and quoted video on ID-only X links', async t => {
  const first = '2133857830553698768'
  const second = '2134009075126161575'
  const video = 'https://video.twimg.com/720.mp4?tag=29'
  const request = worker(t, url => {
    const id = url.searchParams.get('id')
    assert.equal(url.href, 'https://platform.twitter.com/embed/Tweet.html?id=' + id)
    if (id === first) return Response.json({
      id_str: first, user: { screen_name: 'rssmrm' }, text: 'Just text', favorite_count: 205
    })
    return Response.json({
      id_str: second, user: { name: 'Tibo', screen_name: 'thsottiaux', profile_image_url_https: 'https://pbs.twimg.com/avatar.jpg' },
      text: 'Live video and audio', favorite_count: 2641, created_at: '2026-12-18T19:33:06.000Z',
      quoted_tweet: {
        id_str: '2133960979360985268', user: { name: 'OpenAI', screen_name: 'OpenAI' },
        text: 'A voice model https://t.co/clip', favorite_count: 18531,
        mediaDetails: [{
          url: 'https://t.co/clip', media_url_https: 'https://pbs.twimg.com/poster.jpg',
          original_info: { width: 1920, height: 1080 },
          video_info: { variants: [
            { content_type: 'video/mp4', bitrate: 2176000, url: video },
            { content_type: 'video/mp4', bitrate: 10368000, url: 'https://video.twimg.com/1080.mp4' }
          ] }
        }]
      }
    })
  })
  await visit(request, '/x/' + first, 'https://x.com/i/status/' + first)
  assert.equal(request.calls.length, 0)
  const text = await request('/x/' + first)
  assert.equal(text.status, 200)
  const plain = discord(await text.text())
  assert.ok(plain[0].content.includes('https://x.com/rssmrm/status/' + first))
  assert.equal(plain[1].content, 'Just text')
  assert.equal(plain[2].content, '-# 205 likes')
  const response = await request('/x/' + second)
  assert.equal(response.status, 200)
  const html = await response.text()
  const [section, quote, gallery, counts] = discord(html)
  assert.ok(section.components[0].content.includes('[Tibo](https://x.com/thsottiaux/status/' + second + ')'))
  assert.match(section.components[0].content, /<t:1797622386:R>/)
  assert.equal(section.components[1].content, 'Live video and audio')
  assert.match(quote.content, /OpenAI\/status\/2133960979360985268.*\nA voice model/)
  assert.equal(gallery.items[0].media.url, video)
  assert.match(counts.content, /2\.6K likes/)
  assert.ok(html.includes('property="og:video" content="' + video + '"'))
  assert.equal(await (await request('/x/thsottiaux/' + second)).text(), html)
  assert.equal(request.calls.length, 2)
})

test('X drops untrusted media and preserves photo order, alt text and MP4s', async t => {
  const photo = 'https://pbs.twimg.com/1.jpg'
  const video = 'https://video.twimg.com/2.mp4?tag=1'
  const request = worker(t, () => Response.json({
    id_str: '20', user: { screen_name: 'sam', profile_image_url_https: 'https://example.org/avatar' },
    mediaDetails: [
      { media_url_https: photo, ext_alt_text: 'Ocean' },
      { media_url_https: 'https://pbs.twimg.com/2.jpg', video_info: { variants: [{ content_type: 'video/mp4', url: video }] } },
      { media_url_https: 'https://example.org/3.jpg' },
      { media_url_https: 'https://pbs.twimg.com/4.jpg', video_info: { variants: [{ content_type: 'video/mp4', url: 'https://example.org/4.mp4' }] } }
    ]
  }))
  const page = await (await request('/x/20')).text()
  assert.doesNotMatch(page, /example\.org/)
  assert.deepEqual(discord(page)[1].items, [
    { media: { url: photo }, description: 'Ocean' },
    { media: { url: video } },
    { media: { url: 'https://pbs.twimg.com/4.jpg' } }
  ])
  const selected = await (await request('/x/sam/20/v2')).text()
  assert.deepEqual(discord(selected)[1].items, [{ media: { url: video } }])
  const missing = await (await request('/x/sam/20/p3')).text()
  assert.doesNotMatch(missing, /4\.jpg/)
  const last = await (await request('/x/sam/20/v4')).text()
  assert.deepEqual(discord(last)[1].items, [{ media: { url: 'https://pbs.twimg.com/4.jpg' } }])
  assert.equal(request.calls.length, 1)
})

test('X retains separate cards and links to quotes beyond the first level', async t => {
  const request = worker(t, () => Response.json({
    id_str: '20', user: { screen_name: 'sam' }, text: 'Outer https://example.org/article-old',
    mediaDetails: [{ media_url_https: 'https://pbs.twimg.com/photo.jpg' }],
    card: { url: 'https://example.org/article', binding_values: {
      thumbnail_image: { image_value: { url: 'https://pbs.twimg.com/card.jpg' } }
    } },
    quoted_tweet: {
      id_str: '21', user: { screen_name: 'lee' }, text: 'Inner',
      quoted_tweet: { id_str: '22' }
    }
  }))
  const [, body, gallery, quote] = discord(await (await request('/x/20')).text())
  assert.equal(body.content, 'Outer <https://example.org/article-old>\n\n<https://example.org/article>')
  assert.deepEqual(gallery.items.map(item => item.media.url), ['https://pbs.twimg.com/photo.jpg', 'https://pbs.twimg.com/card.jpg'])
  assert.ok(quote.content.endsWith('Inner\n\n<https://x.com/i/status/22>'))
})

test('Discord plays X video from the public page when the primary lookup fails', async t => {
  const id = '2134028075914739802'
  const video = 'https://video.twimg.com/clouds.mp4'
  const result = {
    rest_id: id, core: { user_results: { result: { core: { screen_name: 'thdxr' } } } },
    details: { full_text: 'Sky https://t.co/a' }, legacy: { lang: 'en' },
    media_entities2: [{
      indices: [4, 18], media_url_https: 'https://pbs.twimg.com/clouds.jpg',
      video_info: { variants: [{ content_type: 'video/mp4', url: video }] }
    }]
  }
  const page = JSON.stringify({ data: { tweet_result_by_rest_id: { result } } })
  const calls = [
    'https://platform.twitter.com/embed/Tweet.html?id=' + id,
    'https://x.com/i/status/' + id, 'https://x.com/thdxr/status/' + id
  ]
  const fallback = worker(t, url => {
    if (url.href === calls[0]) return Response.json({
      id_str: '20', user: { screen_name: 'sam' }, text: 'Wrong post'
    })
    if (url.href === calls[1]) return new Response(null, { status: 307, headers: { Location: calls[2] } })
    assert.equal(url.href, calls[2])
    return new Response('value:' + JSON.stringify(page))
  })
  const recovered = await (await fallback('/x/' + id)).text()
  assert.equal(discord(recovered)[2].items[0].media.url, video)
  assert.doesNotMatch(recovered, /Wrong post/)
  assert.equal(fallback.calls.length, 3)
  for (const [prefix, status] of [['/en', 403], ['/sv,es', 403], ['', 200]]) {
    const request = worker(t, url => {
      if (url.href === calls[0]) return Response.json({}, { status })
      if (url.href === calls[1]) return new Response(null, { status: 307, headers: { Location: '/thdxr/status/' + id } })
      if (url.href === calls[2]) return new Response('value:' + JSON.stringify(page))
      assert.equal(url.hostname, 'translate.googleapis.com')
      assert.equal(url.searchParams.get('q'), 'Sky')
      return Response.json([[[url.searchParams.get('tl') === 'sv' ? 'Himmel' : 'Cielo']], null, 'en'])
    })
    const response = await request(prefix + '/x/' + id)
    assert.equal(response.status, 200)
    const [, body, gallery] = discord(await response.text())
    assert.equal(gallery.items[0].media.url, video)
    assert.doesNotMatch(body.content, /t\.co/)
    assert.deepEqual(request.calls.slice(0, 3).map(url => url.href), calls)
    if (prefix !== '/sv,es') {
      assert.equal(body.content, 'Sky')
      assert.equal(request.calls.length, 3)
    } else {
      assert.match(body.content, /Svenska\nHimmel/)
      assert.match(body.content, /Español\nCielo/)
      assert.deepEqual(request.calls.slice(3).map(url => url.searchParams.get('tl')).sort(), ['es', 'sv'])
    }
  }
})

test('partial X recovery keeps public-page video and survives a missing page', async t => {
  const video = 'https://video.twimg.com/clouds.mp4'
  const clip = {
    rest_id: '21', core: { user_results: { result: { core: { screen_name: 'Lee' } } } },
    details: { full_text: 'Clouds' },
    media_entities2: [{
      media_url_https: 'https://pbs.twimg.com/clouds.jpg',
      video_info: { variants: [{ content_type: 'video/mp4', url: video }] }
    }]
  }
  const quoted = {
    rest_id: '20', core: { user_results: { result: { core: { screen_name: 'sam' } } } },
    details: { full_text: 'Look' }, quoted_tweet_results: { result: clip }
  }
  let available = true
  const request = worker(t, url => {
    if (url.hostname === 'platform.twitter.com') {
      const post = { id_str: '21', user: { screen_name: 'lee' }, text: 'Clouds https://t.co/media' }
      if (url.searchParams.get('id') === '21') return Response.json({ ...post, recovered: true })
      post.mediaDetails = [{ url: 'https://t.co/media', media_url_https: 'https://jf.x.com/images/media-preview/21' }]
      return Response.json({ id_str: '20', user: { screen_name: 'sam' }, text: 'Look', recovered: true, quoted_tweet: post })
    }
    if (!available) return new Response(null, { status: 503 })
    const result = url.pathname.endsWith('/20') ? quoted : clip
    return new Response('value:' + JSON.stringify(JSON.stringify({ data: { tweet_result_by_rest_id: { result } } })))
  })
  for (const id of ['20', '21']) {
    const page = await (await request('/x/' + id)).text()
    assert.equal(discord(page).find(c => c.type === 12)?.items[0].media.url, video)
  }
  available = false
  const page = await (await request('/x/20')).text()
  assert.match(page, /Clouds/)
  assert.match(page, /https:\/\/jf\.x\.com\/images\/media-preview\/21/)
})

test('X can supply a matching public text card when browser capacity runs out', async t => {
  const request = worker(t, (url, headers) => {
    if (url.hostname === 'platform.twitter.com') return new Response(null, { status: 429 })
    assert.equal(url.hostname, 'x.com')
    assert.match(headers.get('User-Agent'), /SharingIsCaring.*link preview/)
    if (url.pathname.startsWith('/i/')) return Response.redirect(url.href.replace('/i/', '/sam/'), 307)
    return new Response(
      '<meta property="og:url" content="https://x.com/sam/status/20">' +
      '<meta property="og:title" content="Sam (@sam) on X">' +
      '<meta property="og:description" content="Sand &amp; sun">'
    )
  })
  const [header, body] = discord(await (await request('/x/20')).text())
  assert.ok(header.content.includes('[Sam](https://x.com/sam/status/20)'))
  assert.equal(body.content, 'Sand & sun')
  assert.equal((await request('/x/21')).status, 307)
})

test('a later embed immediately recovers video after a text-only X fallback', async t => {
  let lookups = 0
  const video = 'https://video.twimg.com/720.mp4'
  const request = worker(t, url => {
    if (url.hostname === 'platform.twitter.com') {
      if (++lookups === 1) return new Response(null, { status: 504 })
      return Response.json({
        id_str: '20', user: { screen_name: 'sam' }, text: 'Launch',
        quoted_tweet: {
          id_str: '21', user: { screen_name: 'lee' }, text: 'Video',
          mediaDetails: [{ media_url_https: 'https://pbs.twimg.com/poster.jpg',
            video_info: { variants: [{ content_type: 'video/mp4', url: video }] } }]
        }
      })
    }
    if (url.pathname === '/i/status/20') return Response.redirect('https://x.com/sam/status/20', 307)
    return new Response('<meta property="og:url" content="https://x.com/sam/status/20"><meta property="og:description" content="Launch">')
  })
  assert.equal(discord(await (await request('/x/20')).text())[1].content, 'Launch')
  assert.ok((await (await request('/x/sam/20')).text()).includes(video))
  assert.ok((await (await request('/x/20', slackbot)).text()).includes(video))
  assert.equal(lookups, 2)
})

test('X rejects unexpected post redirects and unavailable pages before following them', async t => {
  const targets = ['/i/flow/login', '/i/status/21', '//evil.test/u/status/22',
    'https://evil.test/u/status/23', '/u/status/999', '/u/status/25?next=1', null]
  const request = worker(t, url => {
    if (url.hostname === 'platform.twitter.com') return new Response(null, { status: 403 })
    const location = targets[Number(url.pathname.split('/').pop()) - 20]
    return location ? new Response(null, { status: 307, headers: { Location: location } }) : new Response(null, { status: 404 })
  })
  for (const i of targets.keys()) {
    const id = 20 + i
    const response = await request('/x/' + id)
    assert.equal(response.status, 307)
    assert.equal(response.headers.get('Location'), 'https://x.com/i/status/' + id)
    assert.deepEqual(request.calls.slice(2 * i).map(url => url.href), [
      'https://platform.twitter.com/embed/Tweet.html?id=' + id,
      'https://x.com/i/status/' + id
    ])
  }
})

test('Discord shows plain text counts under the video', async t => {
  const avatar = 'https://pbs.twimg.com/profile_images/sam_normal.jpg'
  const video = 'https://video.twimg.com/clouds.mp4'
  const request = worker(t, () => Response.json({
    id_str: '20', user: { name: 'Sam', screen_name: 'sam', profile_image_url_https: avatar },
    text: 'Sky today https://t.co/abc', created_at: '2026-12-13T08:53:44.000Z',
    favorite_count: 1550, reply_count: 0,
    mediaDetails: [{
      media_url_https: 'https://pbs.twimg.com/clouds.jpg', url: 'https://t.co/abc',
      ext_alt_text: 'Clouds above the city',
      video_info: { variants: [{ content_type: 'video/mp4', url: video }] }
    }]
  }))
  const html = await (await request('/x.com/sam/status/20?s=19')).text()
  const parts = discord(html)
  assert.deepEqual(parts.map(p => p.type), [9, 12, 10])
  const [section, gallery, footer] = parts
  assert.equal(section.accessory.type, 11)
  assert.equal(section.accessory.media.url, 'https://pbs.twimg.com/profile_images/sam_200x200.jpg')
  assert.equal(section.components[0].content, '## [Sam](https://x.com/sam/status/20)\n-# @sam · X · <t:1797152024:R>')
  assert.equal(section.components[1].content, 'Sky today')
  assert.deepEqual(gallery.items, [{ media: { url: video }, description: 'Clouds above the city' }])
  assert.deepEqual(footer, { type: 10, content: '-# 1.6K likes · 0 replies' })
  assert.doesNotMatch(html, /\/stats\/|views/)
  assert.match(html, /1,550 likes · 0 replies/)
})

test('compact Slack cards show the Tesla post even when the description is hidden', async t => {
  const text = 'EU countries have voted to approve Assisted Driving across the continent 🇪🇺'
  const path = '/x/2132784551839637855'
  const request = worker(t, () => {
    return Response.json({
      id_str: '2132784551839637855', user: { name: 'Tesla Europe, Middle East & Africa', screen_name: 'teslaeurope',
        profile_image_url_https: 'https://pbs.twimg.com/profile_images/123/tesla_normal.jpg' },
      text, favorite_count: 42516, reply_count: 1878, retweet_count: 5694, view_count: '5669644'
    })
  })
  const response = await request(path, slackbot)
  assert.equal(response.status, 200)
  assert.equal(response.headers.get('Vary'), 'User-Agent')
  assert.equal(response.headers.get('Cache-Control'), 'no-store')
  const html = await response.text()
  assert.ok(html.includes('<title>' + text + '</title>'))
  assert.ok(html.includes('property="og:title" content="' + text + '"'))
  assert.ok(html.includes('name="twitter:title" content="' + text + '"'))
  assert.match(html, /og:site_name" content="@teslaeurope · X"/)
  assert.match(html, /og:description" content="42.5K likes · 1.9K replies · 5.7K reposts · 5.7M views"/)
  assert.match(html, /og:url" content="https:\/\/x.com\/teslaeurope\/status\/2132784551839637855"/)
  const avatar = 'https://pbs.twimg.com/profile_images/123/tesla_200x200.jpg'
  assert.ok(html.includes('property="og:image" content="' + avatar + '"'))
  assert.ok(html.includes('name="twitter:image" content="' + avatar + '"'))
  assert.match(html, /twitter:card" content="summary"/)
  assert.doesNotMatch(html, /discord:component-embed/)
  const telegram = await (await request(path, { headers: { 'User-Agent': 'TelegramBot' } })).text()
  assert.match(telegram, /og:title" content="Tesla Europe, Middle East &amp; Africa \(@teslaeurope\)"/)
  assert.ok(telegram.includes('og:description" content="' + text))
  assert.doesNotMatch(telegram, /og:image|twitter:image/)
  const card = discord(await (await request(path)).text())
  assert.equal(card[0].components[1].content, text)
  await visit(request, path, 'https://x.com/i/status/2132784551839637855', 'Mozilla/5.0 (Android) Slack/26.1')
  assert.equal(request.calls.length, 1)
})

test('X quotes keep both authors, the original video and the outer counts in one Discord card', async t => {
  const video = 'https://video.twimg.com/vid/720.mp4'
  const request = worker(t, url => {
    assert.equal(url.searchParams.get('id'), '2132939004601639129')
    return Response.json({
      id_str: '2132939004601639129', user: { name: 'lavvie🗜️𓅓', screen_name: 'lavsuckss', profile_image_url_https: 'https://pbs.twimg.com/avatar.jpg' },
      lang: 'en', text: 'Already in English https://t.co/quote',
      entities: { urls: [{ url: 'https://t.co/quote', expanded_url: 'https://twitter.com/thijs/status/2132926162313920640?s=20' }] },
      favorite_count: 7, quoted_tweet: {
        id_str: '2132926162313920640', user: { name: 'thijs', screen_name: 'thijs' },
        text: 'The original post.\n\nSecond paragraph. https://t.co/video', favorite_count: 987,
        mediaDetails: [{ url: 'https://t.co/video', media_url_https: 'https://pbs.twimg.com/poster.jpg',
          video_info: {variants: [{content_type: 'video/mp4', bitrate: 2176000, url: video}]}
        }]
      }
    })
  })
  const path = '/en/x/2132939004601639129'
  const html = await (await request(path)).text()
  const [section, quote, gallery, counts] = discord(html)
  const [header, body] = section.components
  assert.equal(header.content, '## [lavvie](https://x.com/lavsuckss/status/2132939004601639129)🗜️𓅓\n-# @lavsuckss · X')
  assert.equal(body.content, 'Already in English')
  assert.equal(quote.content, '>>> **[thijs](https://x.com/thijs/status/2132926162313920640)**  @thijs\nThe original post.\n\nSecond paragraph.')
  assert.deepEqual(gallery.items, [{media: {url: video}}])
  assert.equal(counts.content, '-# 7 likes')
  assert.ok(html.includes('property="og:video" content="' + video + '"'))
  assert.match(html, /og:description" content="Already in English\n\n@thijs: The original post/)
  assert.doesNotMatch(html, /Original · English|A rephrased caption|t\.co\/|987 likes/)
  await visit(request, path, 'https://x.com/i/status/2132939004601639129')
  assert.equal(await (await request('/x/2132939004601639129')).text(), html)
  const slack = await (await request(path, { headers: { 'User-Agent': 'Slackbot' } })).text()
  assert.ok(slack.includes('og:title" content="Already in English — @thijs: The original post."'))
  assert.match(slack, /og:site_name" content="@lavsuckss · X"/)
  assert.match(slack, /og:description" content="Already in English\n\n@thijs: The original post/)
  assert.ok(slack.includes('property="og:video" content="' + video + '"'))
  assert.ok(slack.includes('name="twitter:image" content="https://pbs.twimg.com/poster.jpg"'))
  assert.doesNotMatch(slack, /discord:component-embed|987 likes|avatar\.jpg/)
  assert.deepEqual(request.calls.map(url => url.hostname), ['platform.twitter.com'])
})

test('long X quotes preserve separate galleries, source links and outer statistics', async t => {
  const media = id => ({ media_url_https: 'https://pbs.twimg.com/' + id + '.jpg', ext_alt_text: 'Some alt text. '.repeat(60) })
  const request = worker(t, () => Response.json({
    id_str: '20', user: {name: 'Outer', screen_name: 'owner'}, text: 'Outer caption. '.repeat(150),
    mediaDetails: [media('outside')], favorite_count: 77,
    quoted_tweet: {
      user: {name: 'Inner', screen_name: 'quoted'}, id_str: '21',
      text: 'Inside **the quote**. '.repeat(170) + 'https://example.org/source',
      mediaDetails: [media('a'), media('b')], favorite_count: 12345
    }
  }))
  const html = await (await request('/x/20')).text()
  const [, body, outer, quote, inner, counts] = discord(html)
  assert.match(body.content, /^Outer caption\..*Read full post.*owner\/status\/20/)
  assert.deepEqual(outer.items.map(i => i.media.url), ['https://pbs.twimg.com/outside.jpg'])
  assert.ok(quote.content.includes('Inside \\*\\*the quote\\*\\*'))
  assert.ok(quote.content.includes('[Read full post](https://x.com/quoted/status/21)'))
  assert.ok(quote.content.includes('<https://example.org/source>'))
  assert.deepEqual(inner.items.map(i => i.media.url), ['https://pbs.twimg.com/a.jpg', 'https://pbs.twimg.com/b.jpg'])
  assert.equal(counts.content, '-# 77 likes')
  assert.match(html, /og:image" content="https:\/\/pbs.twimg.com\/outside.jpg"/)
})

test('X reposts show the original once and keep a link for unavailable quotes', async t => {
  const user = { name: 'Sam', screen_name: 'sam' }
  const request = worker(t, url => {
    const ref = { id_str: '21', user: { name: '🌱', screen_name: 'seed_bank' } }
    return Response.json(url.searchParams.get('id') === '20'
      ? { id_str: '20', user, text: 'RT @seed_bank: Hello', retweeted_status: { ...ref, text: 'Hello' } }
      : { id_str: '22', user, text: 'My comment', quoted_tweet: ref })
  })
  const [byline, post] = discord(await (await request('/x/20')).text())
  assert.match(byline.content, /Reposted/)
  assert.equal(post.content, '>>> **🌱**  [@seed_bank](https://x.com/seed_bank/status/21)\nHello')
  const [, comment] = discord(await (await request('/x/22')).text())
  assert.equal(comment.content, 'My comment\n\n<https://x.com/seed_bank/status/21>')
})

test('X notes keep their full text, expanded link, card image and counts', async t => {
  const url = 'https://example.org/project_name#docs'
  const note = 'For the record.\n\n' + 'More details. '.repeat(135)
  const request = worker(t, target => {
    if (target.hostname === 'platform.twitter.com') return Response.json({
      id_str: '20', user: { name: 'Sam', screen_name: 'sam' },
      text: 'For the', note_tweet: { id: 'note' }, favorite_count: 7,
      card: { url: 'https://t.co/doc', binding_values: {
        photo_image_full_size_large: { image_value: { url: 'https://pbs.twimg.com/card_img/pic.jpg' } }
      } }
    })
    assert.equal(target.href, 'https://x.com/sam/status/20')
    const result = {
      rest_id: '20', counts: { retweet_count: 3, reply_count: 5, quote_count: 1, bookmark_count: 0 },
      views: { count: '1100' }, note_tweet: { note_tweet_results: { result: {
        text: note + 'https://t.co/doc', entity_set: { urls: [{ url: 'https://t.co/doc', expanded_url: url }] }
      } } }
    }
    const data = JSON.stringify({ data: { tweet_result_by_rest_id: { result } } })
    return new Response(`<script>value:${JSON.stringify(data)}</script>`)
  })
  const html = await (await request('/x/20')).text()
  const [header, body, gallery, footer] = discord(html)
  assert.ok(header.content.includes('(https://x.com/sam/status/20)'))
  assert.ok(html.includes('property="og:url" content="https://x.com/sam/status/20"'))
  assert.equal(body.content, note + '<' + url + '>')
  assert.equal(gallery.items[0].media.url, 'https://pbs.twimg.com/card_img/pic.jpg')
  assert.deepEqual(footer, {
    type: 10, content: '-# 7 likes · 5 replies · 3 reposts · 1 quote · 0 bookmarks · 1.1K views'
  })
  assert.match(html, /1,100 views/)
  assert.doesNotMatch(html, /\/stats\//)
  await request('/x.com/sam/status/20?s=19')
  assert.deepEqual(request.calls.map(url => url.hostname), ['platform.twitter.com', 'x.com'])
})

test('X completes matching public excerpts before rendering or translating them', async t => {
  const full = 'Books & stories about "home".\nHere is the ending.'
  const request = worker(t, target => {
    const id = target.searchParams.get('id')
    if (target.hostname === 'platform.twitter.com') {
      if (id === '22') return new Response(null, { status: 503 })
      return Response.json({
        id_str: id, user: { name: 'Sam', screen_name: 'sam' }, lang: 'en',
        text: 'Books &amp; stories…', favorite_count: 7,
        ...(id === '20' ? { note_tweet: { id: 'note' } } : { recovered: true })
      })
    }
    if (target.pathname === '/i/status/22') return Response.redirect('https://x.com/sam/status/22', 307)
    const post = target.pathname.split('/').pop()
    const url = 'https://x.com/sam/status/' + post
    assert.equal(target.href, url)
    return new Response(`<meta property="og:url" content="${url}">
      <meta property="og:description" content="Books &amp; stories about…">
      <script>{focalTweetId:"${post}",post:{canonicalPath:"/sam/status/${post}",canonicalUrl:"${url}",
        replyCount:2,screenName:"sam",status:"available",text:${JSON.stringify(post === '23' ? 'Books & stories…' : full)}},isSinglePost:!0}</script>`)
  })
  await visit(request, '/en/x/sam/20', 'https://x.com/sam/status/20')
  assert.equal(request.calls.length, 0)
  const [, body, counts] = discord(await (await request('/en/x/sam/20')).text())
  assert.equal(body.content, full)
  assert.equal(counts.content, '-# 7 likes')
  assert.deepEqual(request.calls.map(url => url.hostname), ['platform.twitter.com', 'x.com'])
  for (const id of ['21', '22']) {
    assert.equal(discord(await (await request('/x/' + id)).text())[1].content, full)
  }
  assert.equal(discord(await (await request('/x/23')).text())[1].content, 'Books & stories…')
})

test('clicks skip providers and X aliases share only successful lookups', async t => {
  const request = worker(t, url => {
    if (url.searchParams.get('id') !== '20') return new Response(null, { status: 404 })
    return Response.json({ id_str: '20', user: { name: 'Jack', screen_name: 'jack' }, text: 'Hello', favorite_count: 7 })
  })
  await visit(request, '/x.com/jack/status/20?ref=discard', 'https://x.com/jack/status/20', 'Mozilla/5.0')
  assert.equal((await request('/example.org/a')).status, 404)
  assert.equal((await request('/link', { method: 'POST', body: 'x'.repeat(4097) })).status, 413)
  assert.equal(await (await request('/link', { method: 'POST', body: 'x.com/jack/status/20' })).text(), '/x/jack/20')
  assert.deepEqual(request.calls, [])

  const preview = await request('/x/20')
  assert.equal(preview.headers.get('Vary'), 'User-Agent')
  assert.equal(preview.headers.get('Cache-Control'), 'no-store')
  assert.match(await preview.text(), /7 likes/)
  const alias = await request('/https://twitter.com/jack/status/20?ref=discard')
  const html = await alias.text()
  assert.match(html, /discord:component-embed/)
  assert.ok(html.includes('<meta name="robots" content="noindex">'))
  assert.ok(html.includes('<link rel="canonical" href="https://x.com/jack/status/20">'))
  assert.match(html, /https:\/\/x.com\/jack\/status\/20/)
  assert.doesNotMatch(html, /discard/)
  await visit(request, '/x/20', 'https://x.com/i/status/20', 'Mozilla/5.0')
  const unavailable = await request('/x/21')
  assert.equal(unavailable.status, 307)
  assert.equal(unavailable.headers.get('Cache-Control'), 'no-store')
  assert.equal((await request('/x/21')).status, 307)
  assert.deepEqual(request.calls.map(url => url.href), [
    'https://platform.twitter.com/embed/Tweet.html?id=20',
    'https://platform.twitter.com/embed/Tweet.html?id=21',
    'https://x.com/i/status/21',
    'https://platform.twitter.com/embed/Tweet.html?id=21',
    'https://x.com/i/status/21'
  ])
})

test('Discord keeps the literal Instagram handle on a Reel with no display name', async t => {
  const post = {
    shortcode: 'DgtCEc7xXdk',
    owner: { username: 'la_vie_de_hayeon', profile_pic_url: 'https://s.cdninstagram.com/avatar.jpg' },
    display_url: 'https://s.cdninstagram.com/poster.jpg',
    video_url: 'https://s.cdninstagram.com/reel.mp4'
  }
  const contextJSON = JSON.stringify({ gql_data: { shortcode_media: post } })
  const request = worker(t, () => Response.json({ contextJSON }))
  const url = 'https://www.instagram.com/reel/DgtCEc7xXdk/'
  const html = await (await request('/' + url + '?fqnt=discard')).text()
  const [section, gallery] = discord(html)
  assert.equal(section.components[0].content, '## [@la_vie_de_hayeon](' + url + ')\n-# Instagram')
  assert.equal(gallery.items[0].media.url, post.video_url)
  assert.equal(await (await request('/r/DgtCEc7xXdk')).text(), html)
})

test('Telegram gets the Instagram video file unless it is too large to play', async t => {
  const ranges = []
  const request = worker(t, (url, headers) => {
    if (url.hostname === 's.cdninstagram.com') {
      ranges.push(headers.get('Range'))
      const size = url.pathname.slice(1, -4)
      return size === 'expired' ? new Response(null, { status: 403 }) : new Response('x', {
        status: 206, headers: { 'Content-Range': 'bytes 0-0/' + size }
      })
    }
    const size = url.pathname.split('/')[2].slice(1)
    const contextJSON = JSON.stringify({ gql_data: { shortcode_media: {
      shortcode: 'v' + size, owner: { username: 'test' },
      edge_media_to_caption: { edges: [{ node: { text: 'A caption' } }] },
      display_url: 'https://s.cdninstagram.com/poster.jpg',
      video_url: 'https://s.cdninstagram.com/' + size + '.mp4'
    } } })
    return Response.json({ contextJSON })
  })
  const telegram = { headers: { 'User-Agent': 'TelegramBot (like TwitterBot)' } }
  const small = await request('/r/v15728640', telegram)
  assert.equal(small.status, 307)
  assert.equal(small.headers.get('Location'), 'https://s.cdninstagram.com/15728640.mp4')
  assert.equal(small.headers.get('Cache-Control'), 'no-store')
  for (const code of ['v15728641', 'vexpired']) {
    const card = await request('/r/' + code, telegram)
    assert.equal(card.status, 200)
    assert.match(await card.text(), /og:description" content="A caption"/)
  }
  assert.deepEqual(ranges, ['bytes=0-0', 'bytes=0-0', 'bytes=0-0'])
  assert.equal((await request('/r/v15728640', { headers: { 'User-Agent': 'WhatsApp/2.0' } })).status, 200)
  assert.equal((await request('/sv/r/v15728640', telegram)).status, 200)
  assert.equal(ranges.length, 3)
})

test('gallery items share the post cache and redirect to the validated CDN', async t => {
  const request = worker(t, () => {
    const post = {
      shortcode: 'abc', owner: { username: 'test', profile_pic_url: 'https://other.example/avatar.jpg' },
      edge_liked_by: { count: 53 }, edge_media_to_comment: { count: 1 },
      edge_sidecar_to_children: { edges: ['a', 'b'].map(id => ({
        node: { display_url: 'https://s.cdninstagram.com/' + id + '.jpg' }
      })) }
    }
    const contextJSON = JSON.stringify({ gql_data: { shortcode_media: post } })
    return new Response(JSON.stringify({ contextJSON }))
  })
  const html = await (await request('/p/abc')).text()
  assert.match(html, /https:\/\/sharing.sh\/media\/instagram\/abc\/1.jpg/)
  assert.equal(discord(html)[0].content, '## [@test](https://www.instagram.com/p/abc/)\n-# Instagram')
  assert.deepEqual(discord(html).at(-1), { type: 10, content: '-# 53 likes · 1 comment' })
  assert.doesNotMatch(html, /other.example/)
  const item = await request('/media/instagram/abc/1.jpg')
  assert.equal(item.status, 307)
  assert.equal(item.headers.get('Location'), 'https://s.cdninstagram.com/b.jpg')
  assert.equal((await request('/media/instagram/abc/0.mp4')).status, 404)
  assert.equal((await request('/media/instagram/abc/10.jpg')).status, 404)
  const selected = await (await request('/p/abc?i=2')).text()
  assert.match(selected, /b\.jpg/)
  assert.doesNotMatch(selected, /a\.jpg/)
  const slack = await (await request('/p/abc?i=2', slackbot)).text()
  assert.match(slack, /og:site_name" content="@test · Instagram"/)
  assert.match(slack, /og:title" content="Photo by @test"/)
  assert.match(slack, /og:image" content="https:\/\/s.cdninstagram.com\/b.jpg"/)
  assert.doesNotMatch(slack, /a\.jpg|discord:component-embed/)
  assert.deepEqual(request.calls.map(url => url.href), ['https://www.instagram.com/p/abc/embed/captioned/'])
})

test('Bluesky counts stay in the text of the post', async t => {
  const request = worker(t, () => Response.json({
    thread: { post: {
      author: { handle: 'a.test' }, record: { text: 'Hello' },
      likeCount: 12345, replyCount: 0, repostCount: 1
    } }
  }))
  const html = await (await request('/b/a.test/xyz')).text()
  const slack = await (await request('/b/a.test/xyz', slackbot)).text()
  assert.match(slack, /og:title" content="Hello"/)
  assert.match(slack, /og:site_name" content="@a.test · Bluesky"/)
  assert.match(slack, /12.3K likes · 0 replies · 1 repost/)
  assert.deepEqual(discord(html).at(-1), { type: 10, content: '-# 12.3K likes · 0 replies · 1 repost' })
  assert.doesNotMatch(html, /\/stats\/|views/)
})

test('people go straight to YouTube without any metadata requests', async t => {
  const request = worker(t, () => assert.fail('no provider calls for a click'))
  for (const [path, suffix] of [
    ['/jNQXAC9IVRw?t=5', '&t=5s'],
    ['/jNQXAC9IVRw', ''],
    ['/youtu.be/jNQXAC9IVRw?t=1m5s&si=discard', '&t=65s'],
    ['/youtube.com/shorts/jNQXAC9IVRw', ''],
    ['/youtube.com/embed/jNQXAC9IVRw?start=5', '&t=5s']
  ]) {
    await visit(request, path, 'https://www.youtube.com/watch?v=jNQXAC9IVRw' + suffix, 'Mozilla/5.0')
  }
})

test('the timestamped player still works when YouTube withholds stats', async t => {
  const request = worker(t, url => url.pathname === '/oembed'
    ? Response.json({ title: 'The video', thumbnail_url: 'https://i.ytimg.com/thumbnail.jpg' })
    : new Response(null, { status: 429 }))
  const html = await (await request('/jNQXAC9IVRw?t=5')).text()
  assert.ok(html.includes('property="og:title" content="The video"'))
  assert.ok(html.includes('property="og:video:url" content="https://www.youtube.com/embed/jNQXAC9IVRw?start=5"'))
  assert.doesNotMatch(html, /likes|views|discord:component-embed/)
})

test('YouTube stops reading the watch page at the split player closing tag', async t => {
  function mockYouTube() {
    const { promise, resolve } = Promise.withResolvers()
    globalThis.fetch = async req => {
      if (new URL(req.url).pathname === '/oembed') {
        return Response.json({ title: await promise, thumbnail_url: 'https://i.ytimg.com/thumbnail.jpg' })
      }
      if (req.url !== 'https://www.youtube.com/watch?v=jNQXAC9IVRw' || req.headers.has('Range')) {
        resolve('Unexpected watch request')
        return new Response(null, { status: 400 })
      }
      const chunks = [
        'x'.repeat(900_000) + '</script>var ytInitialPlay',
        'erResponse = {"videoDetails":{"videoId":"jNQXAC9IVRw","viewCount":321,',
        '"shortDescription":"Watch this"},"microformat":{"playerMicroformatRenderer":{"likeCount":"14"}}};</sc',
        'RiPt>'
      ]
      return new Response(new ReadableStream({
        pull(controller) {
          if (chunks.length) return controller.enqueue(new TextEncoder().encode(chunks.shift()))
          resolve('Read past the player')
          controller.enqueue(new Uint8Array(2 ** 20))
          controller.close()
        },
        cancel() { resolve('Cancelled') }
      }, { highWaterMark: 0 }))
    }
  }
  const request = worker(t, () => assert.fail(), mockYouTube)
  const response = await request('/jNQXAC9IVRw')
  assert.equal(response.status, 200)
  const html = await response.text()
  assert.ok(html.includes('property="og:title" content="Cancelled · 321 views · 14 likes"'))
  assert.match(html, /Watch this/)
})

test('Discord and Slack share one YouTube lookup and get separate timestamped players', async t => {
  const request = worker(t, ({ pathname: path }) => {
    if (path === '/oembed') return Response.json({
      title: 'The video', author_name: 'Creator', width: 200, height: 150, thumbnail_url: 'https://i.ytimg.com/thumbnail.jpg'
    })
    return new Response('ytInitialPlayerResponse = {"videoDetails":{"videoId":"jNQXAC9IVRw","viewCount":"321","shortDescription":"Watch https://example.org/next"},"microformat":{"playerMicroformatRenderer":{"likeCount":"14"}}};')
  })
  const first = await request('/jNQXAC9IVRw?t=5')
  assert.equal(first.status, 200)
  const html = await first.text()
  assert.ok(html.includes('property="og:title" content="The video · 321 views · 14 likes"'))
  assert.ok(html.includes('Creator\n\nWatch https://example.org/next'))
  assert.match(html, /t=5s/)
  assert.ok(html.includes('property="og:type" content="video.other"'))
  assert.ok(html.includes('name="twitter:card" content="player"'))
  assert.ok(html.includes('property="og:image" content="https://i.ytimg.com/thumbnail.jpg"'))
  for (const tag of ['og:video:url', 'og:video:secure_url', 'twitter:player']) {
    assert.ok(html.includes(`"${tag}" content="https://www.youtube.com/embed/jNQXAC9IVRw?start=5"`))
  }
  assert.ok(html.includes('name="twitter:player:height" content="150"'))
  assert.ok(html.includes('type="application/json+oembed" href="https://www.youtube.com/oembed?url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3DjNQXAC9IVRw&amp;format=json"'))
  assert.doesNotMatch(html, /discord:component-embed|og:video:type|video\/mp4/)
  const slack = { headers: { 'User-Agent': 'Slackbot-LinkExpanding 1.0' } }
  const later = await (await request('/youtu.be/jNQXAC9IVRw?t=1m5s', slack)).text()
  assert.ok(later.includes('name="twitter:player" content="https://www.youtube.com/embed/jNQXAC9IVRw?start=65"'))
  assert.doesNotMatch(later, /t=5s/)
  assert.ok(later.includes('property="og:title" content="The video"'))
  assert.match(later, /321 views · 14 likes/)
  const zero = await (await request('/youtube.com/shorts/jNQXAC9IVRw')).text()
  assert.ok(zero.includes('property="og:video:url" content="https://www.youtube.com/embed/jNQXAC9IVRw"'))
  assert.doesNotMatch(zero, /start=/)
  const playlist = await (await request('/jNQXAC9IVRw?t=65&list=PLabc&index=3&lc=Ugj.123')).text()
  assert.ok(playlist.includes('property="og:video:url" content="https://www.youtube.com/embed/jNQXAC9IVRw?start=65&amp;listType=playlist&amp;list=PLabc&amp;index=3"'))
  assert.ok(playlist.includes('property="og:url" content="https://www.youtube.com/watch?v=jNQXAC9IVRw&amp;t=65s&amp;list=PLabc&amp;index=3&amp;lc=Ugj.123"'))
  assert.deepEqual(request.calls.map(url => url.pathname).sort(), ['/oembed', '/watch'])
})

test('the README and API examples shorten and redirect without provider requests', async t => {
  const request = worker(t, () => assert.fail('shortening should not fetch the post'))
  const spec = JSON.parse(readFileSync('assets/openapi.json', 'utf8'))
  const operation = spec.paths['/link'].post
  const examples = [[operation.requestBody.content['text/plain'].example, operation.responses[200].content['text/plain'].example]]
  const guide = readFileSync('assets/index.md', 'utf8')
  for (const [, input, path] of guide.matchAll(/^\| `(https:\/\/[^`]+)` \| `(\/[^`]+)` \|$/gm)) {
    examples.push([input, path])
  }
  const readme = readFileSync('README.md', 'utf8')
  for (const [, input, path] of readme.matchAll(/^\| `(https:\/\/[^`]+)` \| \[.*?\]\(https:\/\/sharing\.sh(\/[^)]+)\)/gm)) {
    examples.push([input, path])
  }
  assert.equal(examples.length, 29)
  for (const [body, path] of examples) {
    const response = await request('/link', { method: 'POST', headers: { 'Content-Type': 'text/plain' }, body })
    assert.equal(response.status, 200)
    assert.match(response.headers.get('Content-Type'), /^text\/plain/)
    assert.equal(await response.text(), path)
    const click = await request(path, { headers: { 'User-Agent': 'Mozilla' } })
    assert.equal(click.status, 307, path)
    assert.match(click.headers.get('Location'), /^https:\/\//)
  }
})

test('the WebMCP tool returns a full URL and accepts an existing share link', async t => {
  const { registerShareTool } = await browserParser(t)
  const origin = 'https://share.example'
  await registerShareTool(undefined, origin)
  let tool
  await registerShareTool({ registerTool(value) { tool = value } }, origin)
  assert.equal(tool.name, 'create_share_link')
  assert.equal(tool.annotations.readOnlyHint, true)
  const result = await tool.execute({ url: 'https://youtu.be/jNQXAC9IVRw?t=1m5s' })
  assert.deepEqual(result, { url: origin + '/jNQXAC9IVRw?t=65' })
  assert.deepEqual(await tool.execute(result), result)
  assert.deepEqual(await tool.execute({ ...result, languages: ['sv', 'es'] }),
    { url: origin + '/sv,es/jNQXAC9IVRw?t=65' })
  await assert.rejects(tool.execute({ url: 'https://example.org/' }), /Unsupported/)
})

test('YouTube keeps the share domain and timestamp for full, shortened and prefixed URLs', async t => {
  const { calls, shareLink } = await browserParser(t)
  const video = 'https://youtu.be/jNQXAC9IVRw'
  for (const [input, suffix] of [
    [origin + '/youtu.be/jNQXAC9IVRw?t=5', '?t=5'],
    [origin + '/jNQXAC9IVRw?t=5', '?t=5'],
    [origin + '/jNQXAC9IVRw?t=5&v=3', '?t=5'],
    [origin + '/https://www.youtube.com/watch?v=jNQXAC9IVRw&t=5s', '?t=5'],
    ['https://youtube.com/shorts/jNQXAC9IVRw?si=discard', ''],
    ['https://www.youtube.com/embed/jNQXAC9IVRw?start=5', '?t=5'],
    ['https://m.youtube.com/watch?v=jNQXAC9IVRw&si=discard&t=1m5s', '?t=65'],
    [video + '?si=discard&t=0', ''],
    [video + '#t=5', '?t=5']
  ]) {
    const link = await shareLink(input, origin)
    assert.equal(link, origin + '/jNQXAC9IVRw' + suffix, input)
  }
  assert.equal(await shareLink('https://x.com/jack/status/20', origin), origin + '/x/jack/20')
  const post = await shareLink('instagram.com/p/jNQXAC9IVRw', origin)
  assert.equal(post, origin + '/p/jNQXAC9IVRw')
  assert.equal(await shareLink('https://bsky.app/profile/a.test/post/xyz', origin), origin + '/b/a.test/xyz')
  assert.equal(await shareLink('https://example.org/jNQXAC9IVRw', origin), undefined)
  assert.ok(calls.every(url => url.pathname.endsWith('/links_bg.wasm')))
})

test('translation prefixes follow the language picker and can be changed or removed', async t => {
  const { shareLink, linkLanguages } = await browserParser(t)
  const original = 'https://youtu.be/jNQXAC9IVRw?si=discard&t=5s'
  const pair = await shareLink(original, origin, ['sv', 'es'])
  assert.equal(pair, origin + '/sv,es/jNQXAC9IVRw?t=5')
  assert.deepEqual(linkLanguages(pair, origin), ['sv', 'es'])
  assert.equal(await shareLink(pair, origin), pair)
  assert.equal(await shareLink(pair, origin, ['de']), origin + '/de/jNQXAC9IVRw?t=5')
  assert.equal(await shareLink(pair, origin, []), origin + '/jNQXAC9IVRw?t=5')
  assert.deepEqual(linkLanguages(origin + '/sv/status/20', origin), [])
  assert.equal(await shareLink(origin + '/p/ABC', origin, ['xx']), undefined)
  for (const bad of [['en','en'], ['xx'], ['sv','es','ja'], ['x/20']]) {
    assert.equal(await shareLink(original, origin, bad), undefined)
  }
  for (const line of readFileSync('assets/languages.txt', 'utf8').trim().split('\n')) {
    const code = line.slice(0, 2)
    assert.equal(await shareLink('x.com/a/status/20', origin, [code]), origin + '/' + code + '/x/a/20')
  }
})

test('bilingual previews share the media and preserve links, handles and the original redirect', async t => {
  const request = worker(t, u => {
    if (u.hostname === 'platform.twitter.com') return Response.json({
      id_str: '20', user: { screen_name: 'sam' }, favorite_count: 7, text: 'Hi @sam https://example.org/a_b?t=5',
      mediaDetails: [{ media_url_https: 'https://pbs.twimg.com/clouds.jpg' }]
    })
    assert.equal(u.hostname, 'translate.googleapis.com')
    assert.equal(u.searchParams.get('q'), 'Hi [0] [1]')
    assert.equal(u.searchParams.get('sl'), 'auto')
    const greeting = u.searchParams.get('tl') === 'sv' ? 'Hej ' : 'Hola '
    return Response.json([[[greeting], ['[0] [1]']], null, 'en'])
  })
  const input = '/sv,es/x.com/sam/status/20?s=19'
  const path = await (await request('/link', { method: 'POST', body: input })).text()
  assert.equal(path, '/sv,es/x/sam/20')
  await visit(request, input, 'https://x.com/sam/status/20')
  assert.deepEqual(request.calls, [])
  const original = await (await request('/x/20')).text()
  assert.deepEqual(request.calls.map(url => url.hostname), ['platform.twitter.com'])
  const html = await (await request(path)).text()
  const [, body, gallery, counts] = discord(html)
  assert.ok(body.content.includes('Svenska\nHej @sam <https://example.org/a_b?t=5>'))
  assert.ok(body.content.includes('Español\nHola @sam <https://example.org/a_b?t=5>'))
  assert.ok(body.content.indexOf('Svenska') < body.content.indexOf('Español'))
  assert.equal(gallery.items.length, 1)
  assert.equal(counts.content, '-# 7 likes')
  const slack = await (await request(path, { headers: { 'User-Agent': 'Slackbot' } })).text()
  assert.match(slack, /property="og:title" content="Hej @sam /)
  assert.match(slack, /property="og:description" content="[^"]*Hej[^"]*Hola/)
  assert.equal(await (await request('/x/20')).text(), original)
  assert.deepEqual(request.calls.map(url => url.hostname), [
    'platform.twitter.com', 'translate.googleapis.com', 'translate.googleapis.com'
  ])
})

test('a known original uses no translation request and shares the other language across both orders', async t => {
  const languages = []
  const request = worker(t, u => {
    if (u.hostname === 'platform.twitter.com') return Response.json({
      id_str: '20', user: { screen_name: 'sam' }, lang: 'en', text: 'A new post'
    })
    languages.push(u.searchParams.get('tl'))
    if (u.searchParams.get('tl') === 'es') return Response.json([[['Una nueva publicación']], null, 'en'])
    return new Response(null, { status: 429 })
  })
  const original = await (await request('/x/20')).text()
  assert.equal(await (await request('/en/x/20')).text(), original)
  assert.deepEqual(languages, [])
  const body = async langs => discord(await (await request('/' + langs + '/x/20')).text())[1].content
  const en = '-# Original · English\nA new post'
  const es = '-# Translated · Español\nUna nueva publicación'
  assert.equal(await body('en,es'), en + '\n\n' + es)
  assert.equal(await body('es'), es)
  assert.equal(await body('es,en'), es + '\n\n' + en)
  assert.equal(await (await request('/sv,en/x/20')).text(), original)
  assert.deepEqual(languages, ['es', 'sv'])
})

test('only an unambiguous Bluesky post language skips translation', async t => {
  const languages = []
  const request = worker(t, u => {
    if (u.hostname === 'public.api.bsky.app') {
      const langs = u.searchParams.get('uri').endsWith('/single') ? ['en'] : ['en', 'fr']
      return Response.json({ thread: { post: { author: { handle: 'a.test' }, record: { text: 'Hello', langs } } } })
    }
    languages.push(u.searchParams.get('tl'))
    return Response.json([[['Hello']], null, 'en'])
  })
  assert.match(await (await request('/en/b/a.test/single')).text(), /Hello/)
  assert.deepEqual(languages, [])
  assert.match(await (await request('/en/b/a.test/multiple')).text(), /Hello/)
  assert.deepEqual(languages, ['en'])
})

test('a failed translation keeps the other language or falls back to the original', async t => {
  const request = worker(t, u => {
    if (u.hostname === 'platform.twitter.com') return Response.json({
      id_str: '20', user: { screen_name: 'jack' }, text: 'A new post'
    })
    if (u.searchParams.get('tl') === 'es') return Response.json([[['Una nueva publicación']], null, 'en'])
    if (u.searchParams.get('tl') === 'en') return Response.json([[['Reworded by Google']], null, 'en'])
    return new Response(null, { status: 429 })
  })
  const original = await (await request('/x/20')).text()
  assert.equal(await (await request('/sv/x/20')).text(), original)
  const partial = await (await request('/sv,es/x/20')).text()
  assert.match(partial, /Español\nUna nueva publicación/)
  assert.doesNotMatch(partial, /Svenska/)
  const pair = await (await request('/en,es/x/20')).text()
  assert.match(pair, /Original · English\nA new post/)
  assert.match(pair, /Español\nUna nueva publicación/)
  assert.doesNotMatch(pair, /Reworded by Google/)
})

test('a SoundCloud track without a caption translates the title under the original', async t => {
  const request = worker(t, url => {
    if (url.hostname === 'translate.googleapis.com') {
      assert.equal(url.searchParams.get('q'), 'Summer day')
      return Response.json([[['Sommardag']]])
    }
    if (url.pathname === '/oembed') return Response.json({
      title: 'Summer day by Forss', author_name: 'Forss', description: 'Promo https://example.com'
    })
    return new Response(null, { status: 404 })
  })
  const path = '/sv/sc/forss/summer-day'
  const card = discord(await (await request(path)).text())
  assert.match(card[0].content, /Summer day/)
  assert.match(card[1].content, /Sommardag/)
  assert.match(await (await request(path, slackbot)).text(), /Sommardag/)
})

test('translation preserves a timestamped YouTube player and the channel name', async t => {
  const request = worker(t, u => {
    if (u.hostname === 'translate.googleapis.com') {
      assert.equal(u.searchParams.get('q'), 'Me at the zoo')
      return Response.json([[[u.searchParams.get('tl') === 'sv' ? 'Jag på zoo' : 'Yo en el zoo']]])
    }
    if (u.pathname === '/oembed') return Response.json({
      title: 'Me at the zoo', author_name: 'jawed', thumbnail_url: 'https://i.ytimg.com/thumbnail.jpg'
    })
    return new Response('ytInitialPlayerResponse = {"videoDetails":{"videoId":"jNQXAC9IVRw","viewCount":"321"}};')
  })
  const html = await (await request('/sv,es/jNQXAC9IVRw?t=5')).text()
  assert.match(html, /og:title" content="SV Jag på zoo · ES Yo en el zoo · 321 views"/)
  assert.match(html, /og:description" content="jawed/)
  assert.ok(html.includes('property="og:video:url" content="https://www.youtube.com/embed/jNQXAC9IVRw?start=5"'))
  assert.doesNotMatch(html, /discord:component-embed/)
})

test('the service worker resolves new navigation URLs locally with the same targets as the edge', async t => {
  const edge = worker(t, () => assert.fail('clicks must skip providers'))
  let onFetch, stored, reads = 0
  globalThis.self = {
    location: new URL(origin),
    navigator: { userAgent: 'Mozilla' },
    addEventListener(type, handler) {
      assert.equal(type, 'fetch')
      onFetch = handler
    }
  }
  globalThis.caches = {
    async match(path, options) {
      assert.equal(path, parserPath)
      assert.equal(options.cacheName, 'sharing-parser')
      reads++
      return stored
    }
  }
  t.after(() => {
    delete globalThis.self
    delete globalThis.caches
  })
  const network = t.mock.method(globalThis, 'fetch', async () => new Response('fallback'))
  await import('../assets/redirect.js')
  function open(path, overrides = {}) {
    let response
    const request = { url: origin + path, method: 'GET', mode: 'navigate', ...overrides }
    onFetch({ request, respondWith(promise) { response = promise } })
    return response
  }
  assert.equal(open('/'), undefined)
  assert.equal(open('/media/instagram/abc/1.jpg'), undefined)
  assert.equal(open('/x/20', { mode: 'cors' }), undefined)
  assert.equal(open('/link', { method: 'POST' }), undefined)
  assert.equal(open('/x/20', { url: 'https://example.org/x/20' }), undefined)
  assert.equal(reads, 0)
  assert.equal(await (await open('/x/20')).text(), 'fallback')
  stored = new Response(await readFile('assets/pkg/links_bg.wasm'), {
    headers: { 'Content-Type': 'application/wasm' }
  })
  for (const path of [
    '/sc/forss/flickermood?t=83', '/jNQXAC9IVRw?list=PLabc&index=2&lc=abc', '/rd/123/comment/zyx',
    '/rd/173399', '/sc/forss/flickermood', '/x/20', '/x/jack/20', '/sv,es/x.com/jack/status/20?s=19', '/x/sam/123/v1',
    '/sv/jNQXAC9IVRw?t=5', '/https://youtu.be/jNQXAC9IVRw?si=a&t=1m5s',
    '/b/bsky.app/3n4dna47nzk2g', '/p/CmUv48DLvxd?i=2',
    '/www.instagram.com/reel/Dg4LBFxBQFx/?cnvx=discard',
    '/gh/anomalyco/thorn/b/dev/cli/ui.blood?L21-L23', '/github.com/o/r/pull/42?issuecomment-76'
  ]) {
    const local = await open(path)
    const remote = await edge(path, { headers: { 'User-Agent': 'Mozilla' } })
    assert.equal(local.status, 307)
    assert.equal(remote.status, 307)
    assert.equal(local.headers.get('Location'), remote.headers.get('Location'), path)
  }
  self.navigator.userAgent = 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_5 like Mac OS X)'
  const mobile = await open('/es/jNQXAC9IVRw?t=5')
  assert.equal(mobile.headers.get('Location'), 'https://m.youtube.com/watch?v=jNQXAC9IVRw&t=5s')
  assert.equal(reads, 2)
  assert.equal(network.mock.callCount(), 1)
  assert.equal(await (await open('/example.org/a')).text(), 'fallback')
  assert.equal(await (await open('/on.soundcloud.com/Token')).text(), 'fallback')
  assert.equal(network.mock.callCount(), 3)
})

test('first clicks use the final X and YouTube URLs without any post or translation lookup', async t => {
  const request = worker(t, () => assert.fail('visitor requests must skip providers'))
  const phone = 'Mozilla/5.0 (Linux; Android 13) Chrome/141.0 Mobile Safari/537.36'
  const desktop = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) Safari/605.1.15'
  for (const [path, agent, destination] of [
    ['/sv,es/x/jack/20', phone, 'https://x.com/jack/status/20'],
    ['/x/20', desktop, 'https://x.com/i/status/20'],
    ['/sv/jNQXAC9IVRw?t=5', phone, 'https://m.youtube.com/watch?v=jNQXAC9IVRw&t=5s'],
    ['/sv/jNQXAC9IVRw?t=5', desktop, 'https://www.youtube.com/watch?v=jNQXAC9IVRw&t=5s'],
    ['/youtu.be/jNQXAC9IVRw?si=discard&t=1m5s', 'Mozilla/5.0 (iPhone)', 'https://m.youtube.com/watch?v=jNQXAC9IVRw&t=65s']
  ]) {
    await visit(request, path, destination, agent)
  }
})

test('public artifacts, chats and Sites work in the browser, API and first-click redirect', async t => {
  const { shareLink } = await browserParser(t)
  const request = worker(t, () => assert.fail('visitor clicks must not load a share'))
  const slug = 'AbcdEfghIjklMnopQrst12'
  const id = 'abcde0123456789fabcde0123456789f'
  const uuid = '11111111-2222-4333-8444-555555555555'
  for (const [source, path] of [
    [`claude.ai/artifact/${slug}`, `/a/${slug}`],
    [`claude.ai/public/artifacts/${uuid}`, `/a/${uuid}`],
    [`chatgpt.com/s/cx_${id}`, `/g/cx_${id}`],
    [`chatgpt.com/share/${uuid}`, `/g/${uuid}`],
    [`chatgpt.com/canvas/shared/${id}`, `/canvas/${id}`],
    ['orbit.demo.chatgpt.site/', '/site/orbit.demo']
  ]) {
    const url = 'https://' + source
    const input = url + '?utm_source=discard#fragment'
    assert.equal(await shareLink(input, origin), origin + path)
    assert.equal(await shareLink(origin + path, origin), origin + path)
    assert.equal(await (await request('/link', { method: 'POST', body: input })).text(), path)
    for (const alias of [path, '/en' + path, '/' + source + '?s=19', '/' + url]) {
      await visit(request, alias, url)
    }
  }
  for (const raw of [
    'chatgpt.com/c/' + uuid, 'chatgpt.com/local/' + uuid, 'claude.ai/chat/' + uuid,
    'chatgpt.com/s/cx_abc', 'claude.ai/artifact/invalid', 'chatgpt.com/canvas/shared/' + id + '/edit',
    'foo.bar.chatgpt.site.evil.example/', 'foo.bar.chatgpt.site/login', 'x@y.z.chatgpt.site/',
    '/site/name.user.evil', '/site/name.-user', '/site/name.user@host', '/g/cx_../../bad',
    'http://user:pass@claude.ai/artifact/' + slug
  ]) {
    assert.equal(await shareLink(raw, origin), undefined, raw)
    assert.equal((await request('/link', { method: 'POST', body: raw })).status, 400, raw)
  }
})

test('shared chats show the first final answer, skipping prompts, tool output and later turns', async t => {
  const id = 'cx_0123456789abcdef0123456789abcdef'
  const request = worker(t, ({ href }) => {
    assert.equal(href, 'https://chatgpt.com/backend-api/wham/shared_threads/' + id)
    return Response.json({title: 'Orbit & Sketch', turns: [
      {items: [
        {type: 'userMessage', text: 'omit prompt'}, {type: 'agentMessage', phase: 'commentary', text: 'omit progress'},
        {type: 'fileChange', text: 'omit files'}, {type: 'agentMessage', text: 'Four planets orbit a sun.'},
        {type: 'agentMessage', phase: 'commentary', text: 'omit follow-up'}
      ]},
      {items: [{type: 'agentMessage', text: 'omit later turn'}]}
    ]})
  })
  const html = await (await request('/g/' + id)).text()
  const [header, body] = discord(html)
  assert.ok(header.content.includes('https://chatgpt.com/s/' + id))
  assert.equal(body.content, 'Four planets orbit a sun.')
  assert.doesNotMatch(html, /omit|backend-api/)
  const card = await (await request('/g/' + id, {headers: {'User-Agent':'Twitterbot/1.0'}})).text()
  assert.match(card, /name="twitter:title" content="Orbit &amp; Sketch"/)
  assert.match(card, /name="twitter:description" content="Four planets orbit a sun\."/)
})

test('artifact screenshots, same-site images and text-only Canvas cards', async t => {
  const image = 'https://test.frame.claudeusercontent.com/_f/ab/_card.jpg'
  const request = worker(t, (url, headers) => {
    switch (url.host) {
      case 'claude.ai':
        assert.match(headers.get('user-agent'), /SharingIsCaring/)
        return new Response(`<meta property="og:title" content="Demo &amp; Example"><meta property="og:description" content="Move the slider."><meta property="og:image" content="${image}">`)
      case 'orbit.demo.chatgpt.site':
        return new Response('<title>Orbit Sketch</title><meta name="description" content="A miniature solar system"><meta property="og:image" content="/orbit.jpg">')
      case 'chatgpt.com':
        return new Response('<title>ChatGPT - Physics</title><meta property="og:image" content="https://broken,host.com/cover.png">')
      default: assert.fail(url.href)
    }
  })
  const artifact = '/a/AbcdEfghIjklMnopQrst12'
  const [header, caption, gallery] = discord(await (await request(artifact)).text())
  assert.match(header.content, /Demo & Example/)
  assert.equal(caption.content, 'Move the slider.')
  assert.equal(gallery.items[0].media.url, image)
  const card = await (await request(artifact, {headers:{'User-Agent':'Twitterbot/1.0'}})).text()
  assert.ok(card.includes('name="twitter:card" content="summary_large_image"'))
  assert.ok(card.includes(`name="twitter:image" content="${image}"`))
  const site = await (await request('/site/orbit.demo')).text()
  assert.ok(site.includes('https://orbit.demo.chatgpt.site/orbit.jpg'))
  const canvas = await (await request('/canvas/abcde0123456789fabcde0123456789f')).text()
  assert.match(canvas, /Physics/)
  assert.doesNotMatch(canvas, /broken,host/)
})

test('unavailable shares fall back to the original without following a sign-in redirect', async t => {
  const request = worker(t, () => Response.redirect('https://example.org/sign-in', 302))
  const response = await request('/site/private.demo')
  assert.equal(response.status, 307)
  assert.equal(response.headers.get('Location'), 'https://private.demo.chatgpt.site/')
  assert.equal(response.headers.get('Cache-Control'), 'no-store')
})

test('GitHub selections survive editing and shortening in the browser', async t => {
  const { repositoryInput, linkLanguages, selectLines, shareLink } = await browserParser(t)
  const file = 'https://github.com/anomalyco/thorn/blob/dev/cli%2Fui.blood'
  const short = origin + '/gh/anomalyco/thorn/b/dev/cli/ui.blood'
  const selected = selectLines(file, origin, 21, 23)
  assert.equal(selected, file + '#L21-L23')
  assert.deepEqual(repositoryInput(selected, origin), { file: true, from: '21', to: '23' })
  for (const host of ['https://github.com:443', 'http://github.com:80', 'github.com:443']) {
    assert.equal(repositoryInput(host + '/o/r/blob/main/a.rs', origin).file, true)
  }
  assert.equal(repositoryInput('https://github.com:80/o/r', origin), undefined)
  assert.equal(await shareLink(selected, origin), short + '?L21-L23')
  assert.equal(await shareLink(selected, origin, ['sv']), undefined)
  assert.equal(await shareLink(origin + '/sv' + short.slice(origin.length), origin), short)
  assert.equal(await shareLink(short + '?L21-L23', origin, []), short + '?L21-L23')
  assert.deepEqual(linkLanguages(short, origin), [])
  assert.equal(selectLines(short + '?L21-L23', origin, 3), short + '?L3')
  assert.equal(selectLines(short + '?plain=1&L21-L23', origin), short + '?plain=1')
  assert.equal(repositoryInput('https://github.com/o/r/pull/42', origin).file, false)
  assert.equal(repositoryInput(origin + '/x/20', origin), undefined)
})

function card(parts) {
  const item = parts.find(p => p.type === 12)?.items[0]
  assert.ok(item?.media.url.startsWith('https://sharing.sh/card/v5/discord/'))
  assert.ok(item.description.length > 0 && item.description.length <= 1024)
  return item
}

async function readCard(request, url, ttl = 300) {
  const res = await request(url.slice('https://sharing.sh'.length), {headers:{'User-Agent':'Slack-ImgProxy'}})
  assert.equal(res.status, 200)
  assert.equal(res.headers.get('content-type'), 'image/png')
  assert.equal(res.headers.get('x-content-type-options'), 'nosniff')
  assert.equal(res.headers.get('cache-control'), 'public, max-age=' + ttl)
  const png = Buffer.from(await res.arrayBuffer())
  assert.equal(png.toString('hex', 0, 8), '89504e470d0a1a0a')
  assert.equal(png.readUInt32BE(16), 1280)
  assert.ok(png.readUInt32BE(20) <= 1280)
  assert.ok(png.length < 150 * 1024)
  return png
}

test('one bounded source fetch feeds Discord selections, Slack and the full file', async t => {
  const request = worker(t, (_, headers) => {
    assert.equal(headers.get('range'), 'bytes=0-131072')
    return new Response('\uFEFFnamespace sample;\r\n\r\nfn hello() {\r\n    print("</script>");\r\n}\r\n', { status: 206 })
  })
  const file = '/gh/test/repo/b/dev/cli/my_file.blood'
  const relative = file + '?L3-L5'
  const target = 'https://github.com/test/repo/blob/dev/cli/my_file.blood#L3-L5'
  const link = await request('/link', { method: 'POST', body: target })
  assert.equal(await link.text(), relative)
  await visit(request, relative, target)
  assert.deepEqual(request.calls, [])
  const html = await (await request('/github.com/test/repo/blob/dev/cli%2Fmy_file.blood?L3-L5')).text()
  const parts = discord(html)
  const item = card(parts)
  assert.equal(item.media.url, 'https://sharing.sh/card/v5/discord' + file + '.png?L3-L5')
  assert.ok(parts.at(-1).content.includes('[cli/my_file.blood](' + target + ')'))
  assert.ok(parts.at(-1).content.includes('[Raw](https://raw.githubusercontent.com/test/repo/dev/cli/my_file.blood)'))
  assert.ok(parts.at(-1).content.includes('[Blame](https://github.com/test/repo/blame/dev/cli/my_file.blood#L3-L5)'))
  assert.ok(parts.at(-1).content.includes('[History](https://github.com/test/repo/commits/dev/cli/my_file.blood)'))
  assert.ok(item.description.endsWith('fn hello() {\n    print("</script>");\n}'))
  assert.match(item.description, /Lines 3–5 of 5/)
  assert.equal(html.split('</script>').length, 2)
  assert.ok(html.includes('property="og:image" content="' + item.media.url + '"'))
  assert.doesNotMatch(html, /namespace sample|<script>alert/)
  const png = await readCard(request, item.media.url)
  assert.deepEqual(await readCard(request, item.media.url), png)
  const slack = await (await request(file + '?L1', slackbot)).text()
  assert.match(slack, /twitter:description" content="namespace sample;"/)
  assert.doesNotMatch(slack, /hello|discord:component-embed/)
  const lineOne = 'https://sharing.sh/card/v5' + file + '.png?L1'
  assert.ok(slack.includes('name="twitter:image" content="' + lineOne + '"'))
  assert.notDeepEqual(await readCard(request, lineOne), png)
  const full = card(discord(await (await request('/sv' + file)).text()))
  assert.match(full.description, /namespace sample;/)
  assert.notDeepEqual(await readCard(request, full.media.url), png)
  assert.deepEqual(request.calls.map(url => url.href), ['https://raw.githubusercontent.com/test/repo/dev/cli/my_file.blood'])
})

test('GitHub file cards handle nested fences, binary files and ignored Range requests', async t => {
  const request = worker(t, (url, headers) => {
    const name = url.pathname.split('/').pop()
    if (name === 'image.png') {
      assert.equal(headers.get('range'), 'bytes=0-15')
      return new Response(Uint8Array.from([137,80,78,71,13,10,26,10]))
    }
    if (name === 'bad.bin') return new Response('private\0bytes')
    if (name === 'README.md') return new Response('# Project\n```js\nhello()\n```\n')
    return new Response('line\n'.repeat(27000) + 'outside range')
  })
  const parts = async file => discord(await (await request('/gh/example/test/b/main/' + file)).text())
  assert.equal((await parts('image.png'))[1].items[0].media.url, 'https://raw.githubusercontent.com/example/test/main/image.png')
  assert.equal((await parts('bad.bin'))[1].content, 'Binary file')
  assert.match(card(await parts('README.md')).description, /```js\nhello\(\)/)
  const big = await parts('big.c?L27001')
  assert.match(big.at(-1).content, /Open line 27001 on GitHub/)
  assert.equal(big.length, 2)
})

test('GitHub PR summaries, comments, reviews and file links show distinct content', async t => {
  const user = { login: 'user-name', avatar_url: 'https://avatars.githubusercontent.com/u/1?v=4' }
  const base = 'https://github.com/org/my_repo/pull/42'
  const patch = '@@ -10,2 +10,2 @@ fn a\n-if (old)\n+if (new)\n {}'
  const request = worker(t, ({ hostname, pathname }, headers) => {
    if (hostname === 'patch-diff.githubusercontent.com') {
      assert.equal(pathname, '/raw/org/my_repo/pull/42.diff')
      return new Response('diff --git a/foo.rs b/foo.rs\n' + patch)
    }
    assert.equal(hostname, 'api.github.com')
    assert.equal(headers.get('accept'), 'application/vnd.github.text+json')
    if (pathname.endsWith('/issues/comments/42')) return Response.json({
      html_url: base + '#issuecomment-42', user, body: 'A reply'
    })
    if (pathname.endsWith('/pulls/comments/23')) return Response.json({
      html_url: base + '#discussion_r23', user, body: 'A review', path: 'foo.rs', line: 10, diff_hunk: patch
    })
    if (pathname.endsWith('/reviews/33')) return Response.json({
      html_url: base + '#pullrequestreview-33', state: 'APPROVED', user, body: 'Ship it'
    })
    return Response.json({
      title: 'Fix [the_name] 👋', body_text: 'Summary\n\n#123 is fixed', merged: true, state: 'closed', user,
      additions: 31, deletions: 1, changed_files: 1, comments: 1, review_comments: 4
    })
  })
  const parts = async suffix => discord(await (await request('/gh/org/my_repo/pr/42' + suffix)).text())
  const [header, summary, footer] = await parts('')
  const content = header.components[0].content
  assert.ok(content.includes('[org/my_repo](https://github.com/org/my_repo)'))
  assert.ok(content.includes('[Pull request #42](' + base + ')'))
  assert.match(content, /Merged · @user-name/)
  assert.ok(summary.content.includes('123 is fixed') && !summary.content.includes('Summary'))
  assert.equal(footer.content, '-# +31 −1 · 1 file · 5 comments · [Diff](' + base + '/files) · [Commits](' + base + '/commits)')
  assert.equal((await parts('?issuecomment-42'))[1].content, 'A reply')
  const review = await parts('/files?discussion_r23')
  assert.equal(review[1].content, 'A review')
  assert.match(card(review).description, /-if \(old\)\n\+if \(new\)/)
  assert.match(card(await parts('?pullrequestreview-33')).description, /Approved/)
  const files = await parts('/files')
  assert.match(card(files).description, /\+1 −1/)
  assert.match(card(files).description, /-if \(old\)\n\+if \(new\)/)
  await readCard(request, card(files).media.url)
  assert.equal(request.calls.length, 5)
  const unrelated = await request('/gh/org/my_repo/pr/45?issuecomment-42')
  assert.equal(unrelated.status, 307)
})

test('GitHub API fallback uses the public page and follows only numeric repository moves', async t => {
  const request = worker(t, ({ hostname, pathname }) => {
    if (hostname === 'github.com') return new Response(
      '<meta property="og:title" content="Fast &amp; small · Issue #2 · o/r">' +
      '<meta property="og:description" content="Details &amp; context">')
    if (pathname.endsWith('/issues/2')) return new Response('', { status: 429 })
    if (pathname.startsWith('/repositories/')) return Response.json({ title: 'After move', state: 'open' })
    const url = pathname.endsWith('/issues/1') ? 'https://api.github.com/repositories/15/issues/1' : 'https://example.org/other'
    return Response.json({ message: 'Moved Permanently', url }, { status: 301 })
  })
  const moved = discord(await (await request('/gh/o/r/i/1')).text())
  assert.match(card(moved).description, /After move/)
  const limited = discord(await (await request('/gh/o/r/i/2')).text())
  assert.match(card(limited).description, /Fast & small/)
  assert.equal(limited[1].content, 'Details & context')
  assert.equal((await request('/gh/o/r/i/3')).status, 307)
  assert.deepEqual(request.calls.map(url => url.hostname + url.pathname), [
    'api.github.com/repos/o/r/issues/1', 'api.github.com/repositories/15/issues/1',
    'api.github.com/repos/o/r/issues/2', 'github.com/o/r/issues/2', 'api.github.com/repos/o/r/issues/3'
  ])
})

const greenAvatar = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAFQAAABUCAMAAAArteDzAAAAA1BMVEUTv0cy/0a3AAAAHklEQVRYw+3BAQ0AAADCoPdPbQ43oAAAAAAAAIAnAxvkAAEeS6SYAAAAAElFTkSuQmCC', 'base64')

test('a GitHub cover fits the full description, shows the owner and links into the README', async t => {
  const path = '/gh/notes-supply/hyvel'
  const base = 'https://github.com/notes-supply/hyvel'
  const owner = 'https://avatars.githubusercontent.com/u/270898359'
  const description = 'An Android keyboard for English, Swedish and the sentences in between. Tap or swipe with both languages active, on device.'
  const toc = [
    { level: 2, text: 'Try it', anchor: 'try-it' },
    { level: 2, text: 'Install the public alpha', anchor: 'install-the-public-alpha' },
    { level: 2, text: 'License', anchor: 'license' }
  ]
  const data = {
    refInfo: { name: 'main' }, commitCount: 33,
    overviewFiles: [{ preferredFileType: 'readme', headerInfo: { toc } }],
    sidebarAboutData: {
      description, stargazerCount: 1, forksCount: 1,
      repo: { ownerAvatarUrl: owner + '?s=60&v=4', license: { spdxId: 'MIT' } }
    }
  }
  const request = worker(t, ({ href }) => {
    if (href === owner + '?s=84&v=4') return new Response(greenAvatar)
    if (href.endsWith('/contributors')) return Response.json({ contributorCount: 2 })
    if (href.endsWith('/languages')) return Response.json({ languages: [
      { name: 'Other', percentage: 50, color: '#ededed' },
      { name: 'Java', percentage: 17.1, color: '#b07219' },
      { name: 'Rust', percentage: 32.9, color: '#dea584' }
    ] })
    assert.equal(href, base)
    return new Response(`<meta property="og:url" content="${base}">
      <script data-target="react-app.embeddedData">${JSON.stringify(data)}</script>`)
  })
  await visit(request, path, base)
  assert.deepEqual(request.calls, [])
  const page = await (await request(path)).text()
  assert.match(page, /name="theme-color" content="#dea584"/)
  const parts = discord(page, 0xdea584)
  assert.deepEqual(parts.map(p => p.type), [12, 10, 10])
  const item = card(parts)
  assert.ok(item.description.endsWith('\n' + description))
  assert.match(item.description, /MIT · Rust 32\.9% · Java 17\.1% · Other 50% · default branch main/)
  assert.equal(parts[1].content, [
    `[README](${base}#readme)`, `[Try it](${base}#try-it)`, `[Install the public alpha](${base}#install-the-public-alpha)`
  ].join(' · '))
  assert.equal(parts[2].content, `[33 commits](${base}/commits)`)
  const anchored = await (await request('/preview', { method: 'POST', body: path + '#installation' })).json()
  assert.deepEqual(anchored.component.components, parts)
  assert.equal(request.calls.length, 3)
  const png = await readCard(request, item.media.url)
  assert.ok(png.readUInt32BE(20) > 500)
  assert.ok(png.includes(Buffer.from([0x13, 0xbf, 0x47])))
  assert.deepEqual(await readCard(request, origin + '/card/v4/discord' + path + '.png?r=1234567890abcdef'), png)
  assert.deepEqual(request.calls.slice(3).map(u => u.href), [owner + '?s=84&v=4'])
})

test('GitHub custom social artwork stays full size alongside native details and shortcuts', async t => {
  const project = 'aliumutidiz/frame-rust'
  const base = 'https://github.com/' + project
  const artwork = 'https://repository-images.githubusercontent.com/1495221850/f8f1b2cb-f4d8-4e98-81a3-25f3dcd49a17'
  const request = worker(t, ({ hostname, pathname }) => {
    assert.equal(hostname, 'github.com')
    if (pathname.endsWith('/contributors')) return Response.json({ contributorCount: 1 })
    if (pathname.endsWith('/languages')) return Response.json({ languages: [
      { name: 'Rust', percentage: 89.8, color: '#dea584' },
      { name: 'Other', percentage: 10.2, color: '#aaaaaa' }
    ] })
    assert.equal(pathname, '/' + project)
    return new Response(`<meta property="og:url" content="${base}">
      <meta property="og:image" content="${artwork}">
      <meta property="og:image:alt" content="Wallpaper engine &amp; live preview">
      <meta name="octolytics-dimension-repository_id" content="1495221850">
      <script>{"localNavigation":[{"id":"issues","count":2},{"id":"pull-requests","count":0}]}</script>
      <script data-target="react-app.embeddedData">{"commitCount":114,
        "overviewFiles":[{"preferredFileType":"readme"},{"preferredFileType":"license","tabName":"MIT"}],
        "sidebarAboutData":{"description":"A lightweight wallpaper engine","stargazerCount":30,"forksCount":0,
          "repo":{"ownerAvatarUrl":"https://avatars.githubusercontent.com/u/1?v=4"},
          "sections":{"releases":{"releaseCount":18}}}}</script>`)
  })
  const path = '/github.com/' + project
  await visit(request, path, base)
  assert.equal(request.calls.length, 0)
  const page = await (await request(path)).text()
  assert.match(page, /name="theme-color" content="#dea584"/)
  const parts = discord(page, 0xdea584)
  const preview = await (await request('/preview', { method: 'POST', body: path })).json()
  assert.deepEqual(preview.component.components, parts)
  assert.equal(parts[0].content, `## [${project}](${base})\nA lightweight wallpaper engine`)
  assert.equal(parts[1].items[0].media.url, artwork)
  assert.equal(parts[1].items[0].description, 'Wallpaper engine & live preview')
  const details = parts.slice(2).map(p => p.content).join('\n')
  for (const [label, target] of [
    ['30 stars', '/stargazers'], ['1 contributor', '/graphs/contributors'], ['README', '#readme'],
    ['18 releases', '/releases'], ['114 commits', '/commits'], ['2 issues', '/issues']
  ]) assert.ok(details.includes(`[${label}](${base}${target})`))
  assert.match(details, /Rust 89\.8% · MIT/)
  for (const html of [page, await (await request('/gh/' + project, slackbot)).text(),
    await (await request(path, { headers: { 'User-Agent': 'TelegramBot' } })).text()]) {
    assert.ok(html.includes(`property="og:image" content="${artwork}"`))
    assert.ok(html.includes(`name="twitter:image" content="${artwork}"`))
    assert.match(html, /30 stars · 0 forks · 1 contributor/)
    assert.doesNotMatch(html, /\/card\/|avatars\.githubusercontent/)
  }
  assert.equal(request.calls.length, 3)
})

test('GitHub custom artwork survives oversized escaped alt text', async t => {
  const image = 'https://repository-images.githubusercontent.com/42/ab-cd'
  const request = worker(t, ({ pathname }) => pathname.includes('/_sidebar/')
    ? new Response('', { status: 429 })
    : new Response(`<meta property="og:url" content="https://github.com/o/r">
      <meta property="og:image" content="${image}">
      <meta property="og:image:alt" content="${'&lt;'.repeat(750)}">
      <meta property="og:description" content="Still visible">`))
  const parts = discord(await (await request('/gh/o/r')).text())
  assert.match(parts[0].content, /Still visible/)
  assert.deepEqual(parts[1].items, [{ media: { url: image }, description: 'o/r' }])
})

test('one repository lookup feeds the compact image, activity links, alt text and Slack', async t => {
  const base = 'https://github.com/owner/my_repo'
  const about = {
    description: 'A tiny library for 🦀 and 日本語', stargazerCount: 5001, forksCount: 1,
    sections: { releases: { releaseCount: 4 } },
    repo: { ownerAvatarUrl: 'https://avatars.githubusercontent.com/u/1?s=60&v=4' }
  }
  const request = worker(t, ({ hostname, pathname }, headers) => {
    assert.equal(hostname, 'github.com')
    if (pathname === '/owner/my_repo') {
      assert.equal(headers.get('range'), 'bytes=0-245759')
      return new Response(`<meta property="og:url" content="${base}">
        <meta property="og:image" content="https://opengraph.githubassets.com/hash/owner/my_repo">
        <script>{"localNavigation":[{"id":"issues","count":5001},{"id":"pull-requests","count":0}]}</script>
        <script data-target="react-app.embeddedData">{"payload":{"codeViewRepoRoute":{
          "refInfo":{"name":"main"},"overview":{"commitCount":"12,345","overviewFiles":[
          {"preferredFileType":"readme"},{"preferredFileType":"license","tabName":"MIT"},
          {"preferredFileType":"license","tabName":"Apache-2.0"}],"sidebarAboutData":${JSON.stringify(about)}}}}}</script>`)
    }
    assert.equal(headers.get('accept'), 'application/json')
    if (pathname.endsWith('/contributors')) return Response.json({ contributorCount: 2 })
    assert.equal(pathname, '/owner/my_repo/_sidebar/languages')
    return Response.json({ languages: [
      { name: 'Rust', percentage: 80.4, color: '#dea584' },
      { name: 'C++', percentage: 19.6, color: '#f34b7d' }
    ] })
  })
  const path = '/gh/owner/my_repo'
  await visit(request, path, base)
  assert.deepEqual(request.calls, [])
  const parts = discord(await (await request(path)).text(), 0xdea584)
  assert.equal(parts[0].components[0].content, '## [owner/my_repo](' + base + ')\n' + about.description)
  assert.equal(parts[0].accessory.media.url, 'https://avatars.githubusercontent.com/u/1?s=192&v=4')
  const item = card(parts)
  assert.match(item.description, /5001 stars · 1 fork · 2 contributors · 12345 commits · 5K\+ open issues · 0 open PRs/)
  assert.match(item.media.url, /my_repo\.png\?r=[0-9a-f]{16}$/)
  assert.match(item.description, /MIT · Apache-2.0 · Rust 80\.4% · C\+\+ 19\.6% · default branch main/)
  assert.equal(parts.at(-1).content, [
    `[README](${base}#readme)`, `[4 releases](${base}/releases)`,
    `[12.3K commits](${base}/commits)`, `[5K+ issues](${base}/issues)`, `[0 PRs](${base}/pulls)`
  ].join(' · '))
  const png = await readCard(request, item.media.url)
  assert.ok(png.readUInt32BE(20) <= 400, 'repository summary should fit in one short image')
  assert.deepEqual(await readCard(request, item.media.url), png)
  const slack = await (await request(path, slackbot)).text()
  assert.match(slack, /Rust 80\.4%/)
  assert.match(slack, /12345 commits/)
  const full = item.media.url.replace('/discord/', '/')
  assert.ok(slack.includes(full))
  assert.notDeepEqual(await readCard(request, full), png)
  assert.doesNotMatch(slack, /discord:component-embed/)
  assert.deepEqual(request.calls.map(url => url.pathname).sort(), [
    '/owner/my_repo', '/owner/my_repo/_sidebar/contributors', '/owner/my_repo/_sidebar/languages'
  ])
})

test('only an uncached repository image asks for up to three contributor portraits', async t => {
  const cdn = 'https://avatars.githubusercontent.com/u/'
  const request = worker(t, ({ href }) => {
    if (href.startsWith(cdn + '1?') || href.startsWith(cdn + '9?')) return new Response(greenAvatar)
    if (href.startsWith(cdn + '2?')) return Response.redirect('https://example.org/avatar')
    if (href.startsWith(cdn + '3?')) return new Response('x'.repeat(32769))
    if (href.endsWith('/contributors')) return Response.json({
      contributorCount: 4,
      contributors: [1, 2, 3, 4].map(id => ({ avatarUrl: cdn + id + '?s=64&extra=ignore' }))
    })
    if (href.endsWith('/languages')) return Response.json({ languages: [
      { name: 'Go', percentage: 100, color: '#00add8' }
    ] })
    return new Response(`<meta property="og:url" content="${href}">
      <script data-target="react-app.embeddedData">{"commitCount":42,"sidebarAboutData":{
        "description":"A small project","stargazerCount":5,"forksCount":2,
        "repo":{"ownerId":${href.endsWith('/cold') ? 9 : 1}}}}</script>`)
  })
  const path = '/gh/o/r'
  await visit(request, path, 'https://github.com/o/r')
  assert.equal(request.calls.length, 0)
  const parts = discord(await (await request(path)).text())
  assert.deepEqual(parts.map(p => p.type), [12, 10])
  assert.match(card(parts).description, /o\/r · 5 stars · 2 forks · 4 contributors .*Go 100%\nA small project/)
  assert.equal(parts[1].content, '[42 commits](https://github.com/o/r/commits)')
  assert.equal(request.calls.length, 3)
  for (const url of [card(parts).media.url, 'https://sharing.sh/card/v5/gh/o/cold.png']) {
    request.calls.length = 0
    const png = await readCard(request, url)
    assert.ok(png.readUInt32BE(20) > 500)
    assert.ok(png.includes(Buffer.from([0x13, 0xbf, 0x47])))
    assert.deepEqual(await readCard(request, url), png)
    const ids = url.includes('cold') ? [1, 2, 3, 9] : [1, 2, 3]
    assert.equal(request.calls.length, url.includes('cold') ? 7 : 3)
    assert.deepEqual(request.calls.slice(-ids.length).map(url => url.href).sort(), ids.map(id => cdn + id + '?s=84&v=4'))
  }
})

test('activity updates change the links without invalidating the same repository image', async t => {
  async function preview(stars, pulls, commits, { description = '', user = 7, owner = 6 } = {}) {
    const request = worker(t, ({ href }) => {
      if (href.endsWith('/contributors')) return Response.json({
        contributors: [{ avatarUrl: 'https://avatars.githubusercontent.com/u/' + user }]
      })
      if (href.includes('/_sidebar/')) return Response.json({})
      return new Response(`<meta property="og:url" content="https://github.com/o/r">
        <script>{"localNavigation":[{"id":"pull-requests","count":${pulls}}]}</script>
        <script data-target="react-app.embeddedData">{"commitCount":${commits},
          "sidebarAboutData":{"stargazerCount":${stars},"forksCount":2,"description":"${description}",
            "repo":{"ownerAvatarUrl":"https://avatars.githubusercontent.com/u/${owner}"}}}</script>`)
    })
    return discord(await (await request('/gh/o/r')).text())
  }
  const first = await preview(40, 1, 0)
  assert.equal(first.at(-1).content, '[1 PR](https://github.com/o/r/pulls)')
  const more = await preview(40, 2, 1)
  assert.equal(more.at(-1).content, '[1 commit](https://github.com/o/r/commits) · [2 PRs](https://github.com/o/r/pulls)')
  assert.equal(card(first).media.url, card(more).media.url)
  assert.notEqual(card(more).media.url, card(await preview(41, 2, 1)).media.url)
  for (const change of [{ description: 'New text' }, { user: 8 }, { owner: 9 }]) {
    assert.notEqual(card(more).media.url, card(await preview(40, 2, 1, change)).media.url)
  }
})

test('a lone repository counter stays in native text', async t => {
  const request = worker(t, ({ href }) => href.includes('/_sidebar/') ? Response.json({}) :
    new Response(`<meta property="og:url" content="https://github.com/o/r">
      <script data-target="react-app.embeddedData">{"sidebarAboutData":{"stargazerCount":8}}</script>`))
  const parts = discord(await (await request('/gh/o/r')).text())
  assert.equal(parts.at(-1).content, '8 stars')
  assert.ok(!parts.some(p => p.type === 12))
})

test('repository sidebars recover independently, and a complete chart replaces a cached partial one', async t => {
  const api = []
  const avatars = []
  function preview(limited) {
    return worker(t, ({ hostname, pathname, search }) => {
      if (hostname === 'avatars.githubusercontent.com') {
        avatars.push(pathname)
        return new Response('unavailable', { status: 503 })
      }
      if (hostname === 'github.com') {
        if (pathname.startsWith('/o/r/_sidebar/')) return new Response('', { status: 429 })
        return new Response(`<meta property="og:url" content="https://github.com/o/r">
          <script data-target="react-app.embeddedData">{"commitCount":42,"sidebarAboutData":{
            "stargazerCount":5,"forksCount":2,"sections":{"languages":true,"contributors":true}}}</script>`)
      }
      api.push(pathname + search)
      if (limited) return new Response('', { status: 403 })
      if (pathname.endsWith('/languages')) return Response.json({ Shell: 100, Rust: 300 })
      if (search === '?per_page=3') return Response.json([
        { avatar_url: 'https://avatars.githubusercontent.com/u/42?v=4' },
        { avatar_url: 'https://example.org/a.png' }
      ])
      return Response.json([{}], { headers: {
        Link: '<https://api.github.com/repos/o/r/contributors?per_page=1&page=2>; rel="next", <https://api.github.com/repos/o/r/contributors?per_page=1&page=125>; rel="last"'
      } })
    })
  }
  const busy = preview(true)
  const partial = card(discord(await (await busy('/gh/o/r')).text(), 0x66e0c3))
  assert.doesNotMatch(partial.description, /%|contributors/)
  const old = await readCard(busy, partial.media.url, 60)
  assert.deepEqual(api, ['/repos/o/r/languages'])
  api.length = 0
  const healthy = preview(false)
  const full = card(discord(await (await healthy('/gh/o/r')).text(), 0xdea584))
  assert.notEqual(full.media.url, partial.media.url)
  assert.match(full.description, /125 authors \(including anonymous\) · 42 commits · Rust 75% · Shell 25%/)
  assert.deepEqual(api, ['/repos/o/r/languages', '/repos/o/r/contributors?anon=1&per_page=1'])
  const png = await readCard(healthy, full.media.url)
  assert.ok(png.readUInt32BE(20) > old.readUInt32BE(20))
  assert.deepEqual(await readCard(healthy, partial.media.url), png)
  assert.equal((await healthy('/card/v5/gh/o/r.png?r=invalid')).status, 404)
  assert.equal((await healthy('/card/v5/gh/o/r/b/main/a.rs.png?r=1234567890abcdef')).status, 404)
  assert.deepEqual(api.slice(2), ['/repos/o/r/contributors?per_page=3'])
  assert.deepEqual(avatars, ['/u/42'])
})

test('a busy GitHub edge can use the About panel only for a matching public repository', async t => {
  const request = worker(t, ({ hostname, pathname }) => {
    if (hostname === 'api.github.com') return new Response('', { status: 403 })
    if (pathname.endsWith('/contributors')) return Response.json({ contributorCount: 6 })
    if (pathname.endsWith('/languages')) return Response.json({})
    if (!pathname.endsWith('/about')) return new Response('', { status: 503 })
    const name = pathname.split('/')[2]
    return Response.json({
      repo: { isPrivate: name === 'private', visibilityLabel: name === 'unknown' ? null : 'Public' },
      ownerLogin: 'Org', repoName: name === 'wrong' ? 'different' : name,
      stargazerCount: 12, forksCount: 3, description: 'Data from About'
    })
  })
  const parts = discord(await (await request('/gh/org/project')).text())
  const item = card(parts)
  assert.match(item.description, /org\/project · 12 stars · 3 forks · 6 contributors\nData from About/)
  assert.equal(parts.at(-1).content, '[org/project](https://github.com/org/project)')
  await readCard(request, item.media.url, 60)
  assert.equal(request.calls.length, 5)
  for (const name of ['private', 'unknown', 'wrong']) {
    assert.equal((await request('/gh/org/' + name)).status, 307)
  }
})

test('a known primary language sets the accent even without a breakdown', async t => {
  const request = worker(t, ({ hostname, pathname }) => {
    if (hostname === 'github.com' || pathname.endsWith('/languages')) return new Response('', { status: 503 })
    return Response.json({ full_name: 'o/r', stargazers_count: 7, forks_count: 1, language: 'Go' })
  })
  const item = card(discord(await (await request('/gh/o/r')).text(), 0x00add8))
  assert.match(item.description, /Go/)
  assert.doesNotMatch(item.description, /%/)
})

test('REST recovery separates issues from PRs and respects the tighter cold PNG budget', async t => {
  const request = worker(t, ({ hostname, pathname, search }) => {
    if (hostname === 'github.com') {
      if (pathname === '/o/r/_sidebar/contributors') return Response.json({ contributorCount: 1 })
      return new Response('', { status: 503 })
    }
    if (pathname.endsWith('/languages')) return Response.json({ Go: 100 })
    if (search === '?per_page=1') return Response.json(pathname.endsWith('/commits') ? [] : [{}])
    return Response.json({
      full_name: 'o/r', stargazers_count: 7, forks_count: 0, language: 'Go', has_issues: true, open_issues_count: 8
    })
  })
  const item = card(discord(await (await request('/gh/o/r')).text()))
  assert.match(item.description, /7 stars · 0 forks · 1 contributor · 0 commits · 7 open issues · 1 open PR · Go 100%/)
  assert.equal(request.calls.length, 7)
  await readCard(request, item.media.url, 60)
  assert.equal(request.calls.length, 7)
  request.calls.length = 0
  await readCard(request, 'https://sharing.sh/card/v5/gh/other/repo.png', 60)
  assert.equal(request.calls.length, 5)
})

test('repository previews stay honest on missing sidebars, disabled issues and oversized READMEs', async t => {
  const request = worker(t, ({ hostname, pathname }) => {
    assert.equal(hostname, 'github.com')
    if (pathname.endsWith('/languages')) return new Response('x'.repeat(17000))
    if (pathname.endsWith('/contributors')) return new Response('', { status: 429 })
    if (pathname.endsWith('/about')) return Response.json({
      description: 'Read this', stargazerCount: 99, forksCount: 0, watcherCount: 2,
      repo: { isArchived: true, ownerAvatarUrl: 'https://example.org/a.png' }
    })
    return new Response(`<meta property="og:url" content="https://github.com/o/r">
      <script>{"localNavigation":[{"id":"pull-requests","count":1}]}</script>
      <script data-target="react-app.embeddedData">{"commitCount":"1","overviewFiles":[
        {"preferredFileType":"readme","richText":"${'x'.repeat(250000)}"}],"sidebarAboutData":{"stargazerCount":80}}`)
  })
  const parts = discord(await (await request('/gh/o/r')).text())
  assert.match(parts[0].content, /Archived repository\nRead this/)
  assert.match(card(parts).description, /99 stars · 0 forks · 1 commit · 1 open PR · 2 watchers/)
  assert.doesNotMatch(JSON.stringify(parts), /example\.org|contributors|issues|%|releases/)
  assert.ok(parts.at(-1).content.includes('/pulls)'))
  await readCard(request, card(parts).media.url)
  assert.equal(request.calls.length, 4)
})

test('a private repository never gets a card, even when a sidebar responds', async t => {
  const request = worker(t, url => url.pathname.includes('/_sidebar/')
    ? Response.json({ contributorCount: 4 })
    : new Response('<meta property="og:url" content="https://github.com/o/r"><meta name="octolytics-dimension-repository_public" content="false">'))
  assert.equal((await request('/gh/o/r')).status, 307)
  assert.equal((await request('/card/v5/gh/o/r.png')).status, 404)
})

test('public GitHub pages use their own content and omit private Gists', async t => {
  const data = {
    '/users/ada': { login: 'ada', name: 'Ada', bio: 'Compiler engineer', public_repos: 2 },
    '/repos/ada/test': { full_name: 'ada/test', description: 'Tiny compiler', stargazers_count: 21, forks_count: 1,
      open_issues_count: 19, has_issues: true, has_pull_requests: true, size: 10, pushed_at: '2026-01-01T00:00:00Z' },
    '/repos/ada/test/contents/src': [{ name: 'lib.rs', type: 'file' }, { name: 'tests', type: 'dir' }],
    '/repos/ada/test/releases/tags/v1': { name: 'Stable', tag_name: 'v1', body_text: 'First stable release' },
    '/repos/ada/test/commits/abc1234': { sha: 'abc1234', commit: {message:'Fix a typo'}, stats: { additions:1, deletions:1 } },
    '/repos/ada/test/compare/a...b': { total_commits: 2 },
    '/gists/123abc': { public: true, owner: { login: 'ada' }, files: { 'lib.rs': {content:'zero\none\ntwo'} } },
    '/gists/123def': { public: false, owner: { login: 'ada' }, files: { 'lib.rs': {content:'hidden'} } }
  }
  const request = worker(t, url => {
    if (url.hostname === 'github.com' && url.pathname.startsWith('/ada/test')) {
      return new Response('', { status: 503 })
    }
    if (url.pathname === '/repos/ada/test/pulls') return new Response('', { status: 403 })
    assert.equal(url.hostname, 'api.github.com')
    assert.ok(Object.hasOwn(data, url.pathname), url.pathname)
    return Response.json(data[url.pathname])
  })
  for (const [path, expected] of [
    ['/gh/ada', '2 public repos'], ['/gh/ada/test', '21 stars · 1 fork'],
    ['/gh/ada/test/tree/main/src', 'lib.rs\ntests/'], ['/gh/ada/test/releases/tag/v1', 'First stable release'],
    ['/gh/ada/test/c/abc1234', 'Fix a typo'], ['/gh/ada/test/compare/a...b', '2 commits'],
    ['/gist/ada/123abc?file-lib-rs-L2', 'Line 2 of 3\none']
  ]) {
    const parts = discord(await (await request(path)).text())
    assert.ok(card(parts).description.includes(expected), path)
    if (path === '/gh/ada/test') {
      assert.doesNotMatch(card(parts).description, /issue|PR|100%/)
      for (const section of ['commits', 'issues', 'pulls']) {
        assert.ok(parts.at(-1).content.includes('https://github.com/ada/test/' + section + ')'))
      }
    }
    await readCard(request, card(parts).media.url, path === '/gh/ada/test' ? 60 : 300)
  }
  assert.equal((await request('/gist/ada/123def')).status, 307)
  assert.equal((await request('/gist/someone/123abc')).status, 307)
})

test('PR and file links can still show the correct hunk when a GitHub host is busy', async t => {
  const hash = require('node:crypto').createHash('sha256').update('b.rs').digest('hex')
  const diff = 'diff --git a/a.rs b/a.rs\n@@ -1 +1 @@\n-old\n+one\n' +
    'diff --git a/b.rs b/b.rs\n@@ -7 +7 @@\n-old\n+two\n'
  const request = worker(t, ({ hostname, pathname }, headers) => {
    if (hostname === 'patch-diff.githubusercontent.com') {
      return pathname.endsWith('/42.diff') ? new Response(diff) : new Response('', {status:503})
    }
    if (hostname === 'api.github.com' && pathname.endsWith('/43')) {
      assert.equal(headers.get('accept'), 'application/vnd.github.diff')
      return new Response(diff)
    }
    return new Response('', {status:429})
  })
  const pr = discord(await (await request('/gh/a/r/pr/42')).text())
  assert.match(card(pr).description, /Pull request #42 · a\.rs\n-old\n\+one/)
  assert.ok(pr.at(-1).content.includes('[Diff](https://github.com/a/r/pull/42/files)'))
  await readCard(request, card(pr).media.url)
  const files = discord(await (await request('/gh/a/r/pr/43/files?diff-' + hash + 'R7')).text())
  assert.match(card(files).description, /b\.rs\n-old\n\+two\n\nLine 7 · \+1 −1/)
  assert.doesNotMatch(card(files).description, /a\.rs/)
  await readCard(request, card(files).media.url)
  assert.deepEqual(request.calls.map(url => url.hostname), [
    'api.github.com', 'github.com', 'patch-diff.githubusercontent.com',
    'patch-diff.githubusercontent.com', 'api.github.com'
  ])
})

test('rate-limited GitHub cards retain the PR diffstat and issue body at the edge', async t => {
  const request = worker(t, ({ hostname, pathname }) => {
    if (hostname === 'api.github.com') return new Response('', { status: 403 })
    assert.equal(hostname, 'github.com')
    if (pathname === '/org/test/pull/42/files') return new Response(`
      <meta property="og:title" content="Compare a &amp; b by Ada · Pull Request #42 · org/test">
      <meta property="og:description" content="Use a &amp;gt; b">
      <span title="Status: Merged"></span><relative-time datetime="2026-01-01T00:00:00Z"></relative-time>
      <span id="diffstat"><span class="color-fg-success">+1,231</span><span class="color-fg-danger">−1</span></span>
      <span title="org/test:main" class="commit-ref css-truncate"></span>
      <span title="Ada/test:new-feature" class="commit-ref css-truncate head-ref"></span>
      <span id="files_tab_counter" title="3"></span><span id="conversation_tab_counter" title="1"></span>`)
    return new Response(`<meta property="og:title" content="Issue title">
      <meta property="og:description" content="Cut off ...">
      <script data-target="react-app.embeddedData">{"payload":{"issue":{"number":7,"title":"Issue title",
      "body":"The full body","author":{"login":"Lin"},"totalCommentsCount":2,"state":"OPEN"},"rest":`)
  })
  const pr = discord(await (await request('/gh/org/test/pr/42')).text())
  assert.match(card(pr).description, /Merged · @Ada · Compare a & b · 1 Jan 2026/)
  assert.doesNotMatch(pr.at(-1).content, /<t:|1 Jan 2026/)
  assert.match(card(pr).description, /main ← new-feature/)
  assert.equal(pr[1].content, 'Use a \\> b')
  assert.match(card(pr).description, /\+1231 −1 · 3 files · 1 comment/)
  assert.match(pr.at(-1).content, /\[Diff\]\(https:\/\/github.com\/org\/test\/pull\/42\/files\)/)
  await readCard(request, card(pr).media.url)
  const issue = discord(await (await request('/gh/org/test/i/7')).text())
  assert.match(card(issue).description, /Open · @Lin/)
  assert.equal(issue[1].content, 'The full body')
  assert.match(card(issue).description, /2 comments/)
  await readCard(request, card(issue).media.url)
  assert.deepEqual(request.calls.map(url => url.pathname), [
    '/repos/org/test/pulls/42', '/org/test/pull/42/files', '/repos/org/test/issues/7', '/org/test/issues/7'
  ])
})

test('public GitHub pages retain code and metadata when the API is busy', async t => {
  const pages = {
    '/ada': `<meta property="og:url" content="https://github.com/ada">
      <meta property="og:description" content="ada has 8 repositories available.">
      <span itemprop="name">Ada</span><div data-bio-text="Code &amp; diagrams"></div>
      <a href="https://github.com/ada?tab=followers"><span class="text-bold color-fg-default">3.1k</span></a>`,
    '/orgs/ada/discussions/1': '<meta property="og:title" content="Plans · Q2 · ada · Discussion #1">',
    '/ada/r/tree/main/src': `<script data-target="react-app.embeddedData">{"payload":{"tree":{"items":[
      {"name":"log.rs","contentType":"file"},{"name":"tests","contentType":"directory"}],"totalCount":2},"rest":`,
    '/ada/r/compare/a...b.diff': 'diff --git a/log.rs b/log.rs\n@@ -1 +1 @@\n-old\n+new',
    '/ada/r/commit/abc1234': `<meta property="og:title" content="Ready · ada/r@abc1234">
      <script data-target="react-app.embeddedData">{"payload":{"commitRoute":{"commit":{"oid":"abc1234",
      "authors":[{"login":"ada"}]},"diffEntryData":[{"path":"log.rs","diffLines":[{"text":"@@ -1 +1 @@"},
      {"text":"-old"},{"text":"+new"}]}],"headerInfo":{"additions":1,"deletions":1}}}}`,
    '/ada/r/commit/def5678': `<meta property="og:title" content="Summary only · ada/r@def5678">
      <script data-target="react-app.embeddedData">{"payload":{"commitRoute":{"commit":{"oid":"def5678"},
      "diffEntryData":[{"path":"incomplete.rs","diffLines":[`
  }
  const pagesRead = []
  const request = worker(t, ({ hostname, pathname }) => {
    if (hostname === 'api.github.com') return new Response('', { status: 429 })
    pagesRead.push(pathname)
    assert.equal(hostname, 'github.com')
    assert.ok(Object.hasOwn(pages, pathname))
    return new Response(pages[pathname])
  })
  for (const [path, text] of [
    ['/gh/ada', ['@ada', 'Code & diagrams', '8 public repos', '3.1K followers']],
    ['/gh/orgs/ada/discussions/1', ['Discussion #1 · Plans · Q2']],
    ['/gh/ada/r/tree/main/src', ['log.rs\ntests/', '2 entries']],
    ['/gh/ada/r/compare/a...b', ['a → b', 'log.rs', '-old\n+new']],
    ['/gh/ada/r/c/abc1234', ['Ready', '@ada', 'log.rs', '-old\n+new', '+1 −1']],
    ['/gh/ada/r/c/def5678', ['Summary only', 'Commit def5678']]
  ]) {
    const item = card(discord(await (await request(path)).text()))
    for (const token of text) assert.ok(item.description.includes(token), item.description)
    assert.doesNotMatch(item.description, /incomplete\.rs|Q2 · ada/)
    await readCard(request, item.media.url)
  }
  assert.deepEqual(pagesRead, Object.keys(pages))
})

test('Gist fallback confirms visibility and owner before reading only the chosen file', async t => {
  const raw = []
  const rev = 'a'.repeat(40)
  const request = worker(t, ({ hostname, pathname }, headers) => {
    if (hostname === 'api.github.com') return new Response('', { status: 403 })
    if (hostname === 'gist.github.com') {
      assert.equal(headers.get('range'), 'bytes=0-8191')
      const meta = {
        public: pathname.includes('abcde'),
        owner: 'ada',
        files: ['main.rs', 'file name.rs'],
        description: 'Gist with two files',
        div: 'x'.repeat(9000)
      }
      if (pathname.includes('22222')) delete meta.public
      return Response.json(meta)
    }
    assert.equal(hostname, 'gist.githubusercontent.com')
    raw.push(pathname)
    return new Response('one\ntwo\nthree')
  })
  for (const path of ['ada/11111', 'ada/22222', 'other/abcde', 'ada/abcde?file-absent']) {
    assert.equal((await request('/gist/' + path)).status, 307)
  }
  assert.deepEqual(raw, [])
  const page = await request('/gist/ada/abcde/' + rev + '?file-file-name-rs-L2')
  const item = card(discord(await page.text()))
  assert.match(item.description, /file name\.rs · Line 2 of 3/)
  assert.ok(item.description.endsWith('two'))
  await readCard(request, item.media.url)
  assert.deepEqual(raw, ['/ada/abcde/raw/' + rev + '/file%20name.rs'])
})

test('GitHub pages follow one repository move and keep the original resource', async t => {
  const pagesRead = []
  const request = worker(t, ({ hostname, pathname, href }) => {
    if (hostname === 'api.github.com') return new Response('', { status: 403 })
    pagesRead.push(href)
    if (pathname === '/new/r/issues/1') return new Response('<meta property="og:title" content="Moved">')
    if (pathname === '/old/r/issues/2') return Response.redirect('https://example.org/new/r/issues/2', 301)
    if (pathname === '/old/r/issues/3') return Response.redirect('https://github.com/new/r/issues/4', 301)
    return Response.redirect('https://github.com/new/r/issues/' + pathname.at(-1), 301)
  })
  const item = card(discord(await (await request('/gh/old/r/i/1')).text()))
  assert.match(item.description, /Moved/)
  await readCard(request, item.media.url)
  for (const id of [2, 3, 5]) assert.equal((await request('/gh/old/r/i/' + id)).status, 307)
  assert.deepEqual(pagesRead, ['old/r/issues/1', 'new/r/issues/1', 'old/r/issues/2', 'old/r/issues/3',
    'old/r/issues/5', 'new/r/issues/5'].map(path => 'https://github.com/' + path))
})

test('card URLs accept only canonical GitHub paths and skip unsupported glyphs', async t => {
  const request = worker(t, () => new Response('const key = "你好世界";\nnext();'))
  for (const path of [
    '/card/v5/discord/discord/gh/o/r.png', '/card/v5/discord/sv/hf/org/data.png',
    '/card/v5/x/20.png', '/card/v5/gh/org/project/b/dev/a.js.png?L2-L1',
    '/card/v5/https://github.com/org/project.png', '/card/v5/gh/org/project.png?unused',
    '/card/v5/gh/org/project/b/dev/a.js', '/card/v5/gh/org/project/blob/dev/a.js.png',
    '/card/v5/xx/gh/o/r.png', '/card/v5/sv/sv/gh/o/r.png', '/card/v5/sv/gh/org/project/blob/dev/a.js.png',
    '/card/v5/sv/hf/org/data.png', '/card/v5/sv/https://github.com/org/project.png'
  ]) {
    assert.equal((await request(path)).status, 404, path)
  }
  assert.deepEqual(request.calls, [])
  const file = '/gh/org/project/b/dev/a.js'
  const native = discord(await (await request(file)).text())
  assert.ok(!native.some(p => p.type === 12))
  assert.match(native[1].content, /你好世界/)
  assert.equal((await request('/card/v5' + file + '.png')).status, 404)
  const selected = card(discord(await (await request(file + '?L2')).text()))
  await readCard(request, selected.media.url)
  for (const code of ['sv', 'de,es']) {
    const old = selected.media.url.replace('/discord/gh/', '/discord/' + code + '/gh/')
    await readCard(request, old)
    const page = card(discord(await (await request('/' + code + file + '?L2')).text()))
    assert.equal(page.media.url, selected.media.url)
  }
  assert.equal(request.calls.length, 1)
})

test('anonymous page fallback matches the exact review or reply only', async t => {
  const request = worker(t, ({ hostname, pathname }) => {
    if (hostname === 'api.github.com') return new Response('', {status:429})
    assert.equal(hostname, 'github.com')
    if (pathname === '/org/test/issues/5') return new Response(`
      <script data-target="react-app.embeddedData">{"payload":{"timelineItems":{"edges":[
        {"node":{"url":"https://github.com/org/test/issues/5#issuecomment-6","body":"Right one","author":{"login":"Lin"}}},
        {"node":{"url":"https://github.com/org/test/issues/7#issuecomment-8","body":"Wrong issue","author":{"login":"Ann"}}}
      ]}}}</script>`)
    assert.equal(pathname, '/org/test/pull/42')
    return new Response(`
      <div id="pullrequestreview-33" class="js-targetable-element">
        <div><strong><a class="author" href="/Ada">Ada</a></strong> approved these changes
          <a class="js-timestamp" href="#pullrequestreview-33"><relative-time datetime="2026-01-01T00:00:00Z"></relative-time></a>
        </div>
      </div>
      <div id="issuecomment-88" class="js-targetable-element">
        <a class="author" href="/Sam">Sam</a>
        <a class="js-timestamp" href="#issuecomment-88"><relative-time datetime="2026-01-01T00:00:00Z"></relative-time></a>
        <div class="js-comment-body">Follow <b>up</b></div>
      </div>`)
  })
  const review = card(discord(await (await request('/gh/org/test/pr/42?pullrequestreview-33')).text()))
  assert.match(review.description, /@Ada · Approved · 1 Jan 2026/)
  assert.doesNotMatch(review.description, /Follow up|@Sam/)
  const reply = card(discord(await (await request('/gh/org/test/pr/42?issuecomment-88')).text()))
  assert.match(reply.description, /@Sam · Comment · 1 Jan 2026\nFollow up/)
  assert.equal((await request('/gh/org/test/pr/42?pullrequestreview-3')).status, 307)
  const issue = card(discord(await (await request('/gh/org/test/i/5?issuecomment-6')).text()))
  assert.match(issue.description, /Right one/)
  assert.equal((await request('/gh/org/test/i/5?issuecomment-8')).status, 307)
})

test('changing languages keeps the TikTok route', async t => {
  const { shareLink, linkLanguages } = await browserParser(t)
  for (const path of ['/tt/scout2015/6718335390845095173', '/tt/hull/photo/6718335390845095173', '/tt/6718335390845095173']) {
    assert.deepEqual(linkLanguages(origin + path, origin), [])
    assert.equal(await shareLink(origin + path, origin, []), origin + path)
    assert.equal(await shareLink(origin + path, origin, ['sv', 'es']), origin + '/sv,es' + path)
    assert.equal(await shareLink(origin + '/sv,es' + path, origin, []), origin + path)
  }
})

test('Hugging Face URLs shorten locally and /hf/ is never a translation prefix', async t => {
  const { shareLink, repositoryInput, linkLanguages, selectLines } = await browserParser(t)
  const source = 'https://hf.co/Qwen/Qwen3-8B'
  const short = origin + '/hf/Qwen/Qwen3-8B'
  assert.equal(await shareLink(source + '?utm_source=social', origin), short)
  assert.equal(await shareLink(short, origin, []), short)
  assert.deepEqual(linkLanguages(short, origin), [])
  assert.equal(repositoryInput(short, origin).file, false)
  assert.equal(repositoryInput('http://hf.co:80/org/r', origin).file, false)
  assert.equal(repositoryInput('https://hf.co:443/org/r/blob/main/config.json', origin).file, true)
  assert.equal(repositoryInput('https://hf.co/blog/smolagents', origin), undefined)
  assert.equal(repositoryInput(origin + '/sv/hf/blog/smolagents', origin), undefined)
  assert.equal(await shareLink('https://hf.co/blog/smolagents', origin, ['sv']), origin + '/sv/hf/blog/smolagents')
  assert.equal(await shareLink(source, origin, ['sv']), undefined)
  assert.equal(await shareLink(origin + '/sv/hf/Qwen/Qwen3-8B', origin), short)
  const file = selectLines(source + '/blob/main/config.json', origin, 5, 9)
  assert.equal(await shareLink(file, origin, []), short + '/blob/main/config.json?L5-L9')
  assert.deepEqual(repositoryInput(file, origin), { file: true, from: '5', to: '9' })
  assert.equal(await shareLink('https://huggingface.co/datasets/org/data/viewer/a/train?row=42&utm_medium=feed', origin),
    origin + '/hf/datasets/org/data/viewer/a/train?row=42')
  assert.equal(await shareLink('https://huggingface.co/spaces/org/Test_App', origin), origin + '/hf/spaces/org/Test_App')
})

test('a language chosen before the first URL never carries over to the next', async () => {
  const { previewInput } = await import('../assets/share.js')
  const first = { text: '', languages: ['es'] }
  const blog = 'https://hf.co/blog/x'
  const pasted = previewInput(blog, origin, first, 'insertFromPaste')
  assert.deepEqual(pasted.languages, ['es'])
  assert.deepEqual(previewInput(blog + 'y', origin, pasted.pending, 'insertFromPaste').languages, [])
  for (const base of [origin, '']) {
    assert.deepEqual(previewInput(base + '/sv/hf/blog/x', origin, first).languages, ['sv'])
    assert.deepEqual(previewInput(base + '/sv,fr/x/jack/20', origin).languages, ['sv', 'fr'])
    assert.deepEqual(previewInput(base + '/sv/status/20', origin, first).languages, [])
  }
  assert.deepEqual(previewInput('https://hf.co/o/r', origin, first).languages, [])
  for (const type of ['insertText', 'insertCompositionText']) {
    const typing = previewInput('https://hf.co', origin, first, type)
    assert.deepEqual(previewInput(blog, origin, typing.pending, type).languages, ['es'])
    assert.deepEqual(previewInput(blog, origin, typing.pending, 'insertFromPaste').languages, [])
    assert.deepEqual(previewInput('https://x.com/demo/status/42', origin, typing.pending, type).languages, [])
  }
})

test('Hub line controls use the repository action, never a path component', async t => {
  const { repositoryInput, shareLink } = await browserParser(t)
  for (const repo of ['o/r', 'spaces/o/r', 'datasets/o/r', 'datasets/o/blob']) {
    for (const action of ['raw', 'resolve', 'tree', 'blob']) {
      const path = '/' + repo + '/' + action + '/main/blob/foo/bar'
      const url = 'https://huggingface.co:443' + path
      const short = origin + '/hf' + path
      assert.equal(await shareLink(url, origin), short)
      for (const link of [url, short]) assert.equal(repositoryInput(link, origin).file, action === 'blob', link)
    }
  }
})

test('Hub host names ignore case but owners named Blog or Posts are repositories', async t => {
  const { repositoryInput, shareLink } = await browserParser(t)
  for (const owner of ['Blog', 'Posts']) {
    const path = '/' + owner + '/model/blob/main/a.rs'
    const url = 'https://HuggingFace.co' + path
    const short = origin + '/hf' + path
    assert.equal(await shareLink(url, origin), short)
    for (const link of [url, short]) assert.equal(repositoryInput(link, origin)?.file, true, link)
  }
  assert.equal(repositoryInput('https://HF.co/blog/owner/post', origin), undefined)
  assert.equal(repositoryInput('https://HF.co/posts/owner/123', origin), undefined)
})

test('Hub clicks skip all upstream work and one model lookup covers files, Slack and the PNG', async t => {
  const request = worker(t, () => {
    return Response.json({
      id: 'Qwen/Qwen3-8B', private: false, disabled: false, likes: 1567, downloads: 5400000,
      tags: ['license:apache-2.0', 'base_model:Qwen/Qwen3-8B-Base'], pipeline_tag: 'text-generation',
      library_name: 'transformers', safetensors: { total: 8190735360, parameters: { BF16: 8190735360 } }
    })
  })
  const target = 'https://huggingface.co/Qwen/Qwen3-8B'
  const path = '/hf/Qwen/Qwen3-8B'
  const file = '/resolve/main/model.safetensors?download=true'
  const link = await request('/link', { method: 'POST', body: target + file + '&token=ignore&utm_source=feed' })
  assert.equal(await link.text(), path + file)
  for (const prefix of [path, '/huggingface.co/Qwen/Qwen3-8B', '/' + target]) {
    await visit(request, prefix + file, target + file, 'Mozilla/5.0')
  }
  assert.equal((await request('/card/v5' + path + '/tree/main.png')).status, 404)
  assert.equal((await request('/card/v5' + path + '.png?r=nope')).status, 404)
  assert.deepEqual(request.calls, [])
  const parts = discord(await (await request('/huggingface.co/Qwen/Qwen3-8B')).text())
  const image = card(parts)
  assert.match(image.description, /Qwen3-8B.*Qwen/)
  assert.match(image.description, /Text generation · Transformers · Safetensors · BF16 · Apache 2.0/)
  assert.match(image.description, /8.2B parameters · 5.4M downloads in 30 days · 1,567 likes/)
  assert.ok(parts.at(-1).content.startsWith('[Model card](' + target + ')'))
  assert.ok(parts.at(-1).content.includes('[Community](' + target + '/discussions)'))
  assert.ok(parts.at(-1).content.includes('[Base model](' + target + '-Base)'))
  assert.match(image.media.url, /^https:\/\/sharing\.sh\/card\/v5\/discord\/hf\/Qwen\/Qwen3-8B\.png\?r=[0-9a-f]{16}$/)
  const png = await readCard(request, image.media.url)
  assert.deepEqual(await readCard(request, image.media.url), png)
  const download = discord(await (await request(path + file)).text())
  assert.equal(card(download).media.url, image.media.url)
  assert.ok(download.at(-1).content.includes('[Download file](' + target + file + ')'))
  const slack = await (await request(path, slackbot)).text()
  const full = image.media.url.replace('/discord/', '/')
  assert.ok(slack.includes('name="twitter:image" content="' + full + '"'))
  assert.notDeepEqual(await readCard(request, full), png)
  assert.deepEqual(await readCard(request, image.media.url), png)
  assert.doesNotMatch(slack, /discord:component-embed/)
  assert.equal(request.calls.length, 1)
  const [model] = request.calls
  assert.equal(model.origin + model.pathname, 'https://huggingface.co/api/models/Qwen/Qwen3-8B')
  const fields = model.searchParams.getAll('expand')
  assert.ok(fields.includes('safetensors') && fields.includes('private'))
  assert.ok(!fields.includes('siblings') && !fields.includes('config'))
})

test('Hub dataset, Space, paper and discussion cards keep their own facts, links and artwork', async t => {
  const fixtures = {
    '/api/datasets/lab/test': { private: false, id: 'lab/test', tags: ['format:parquet', 'size_categories:1K<n<10K'],
      description: 'Dataset summary\n\nQuestion answering on a collection of public documents.\n\n… See the full description on the dataset page: ...' },
    '/api/spaces/lab/test': { private: false, id: 'lab/test', sdk: 'gradio', visibility: 'public',
      cardData: { title: 'Try me', short_description: 'Draw a flower </script>.' }, runtime: { stage: 'SLEEPING', errorMessage: 'debug output' } },
    '/api/papers/1706.03762': { title: 'Attention Is All You Need', id: '1706.03762', authors: [{ name: 'Author' }, { name: 'Hidden', hidden: true }],
      publishedAt: '2017-06-12', summary: 'The score was 28.4 on the first task. ' + 'More details '.repeat(90) + 'Final finding.', upvotes: 257 },
    '/api/models/lab/test/discussions/5': { title: 'Better examples', num: 5, status: 'open', repo: { name: 'lab/test' },
      author: { name: 'Alex' }, events: [{ type: 'comment', data: { hidden: true, latest: { raw: 'hidden body' } } }] }
  }
  const request = worker(t, url => {
    return Response.json(fixtures[url.pathname] || {})
  })
  const images = []
  for (const [path, facts, body] of [
    ['datasets/lab/test/viewer/default/train?row=9', /Parquet\n1K–10K rows/, /Question answering/],
    ['spaces/lab/test', /Try me.*lab\nGradio\nSleeping/, /Draw a flower/],
    ['papers/1706.03762', /Author · 2017/, /arxiv.org\/pdf\/1706.03762/],
    ['lab/test/discussions/5', /Better examples · lab\/test #5/, /Discussion/]
  ]) {
    const html = await (await request('/hf/' + path)).text()
    const parts = discord(html)
    const image = card(parts)
    assert.match(image.description, facts)
    assert.match(JSON.stringify(parts), body)
    assert.doesNotMatch(html, /debug output|Hidden|hidden body|See the full description/)
    assert.ok(parts.at(-1).content.startsWith('['))
    if (path.startsWith('papers/')) assert.equal(parts[1].content, fixtures['/api/' + path].summary)
    assert.equal(html.split('</script>').length, 2)
    assert.ok(parts.at(-1).content.includes('https://huggingface.co/' + path))
    images.push(await readCard(request, image.media.url))
  }
  assert.equal(new Set(images.map(png => png.toString('base64'))).size, images.length)
  assert.deepEqual(request.calls.map(url => url.origin + url.pathname),
    Object.keys(fixtures).map(path => 'https://huggingface.co' + path))
})

test('Hub papers keep the full abstract in metadata and use the remaining Discord bytes', async t => {
  const summary = '日本語 "A < B" *results* </script> '.repeat(120) + 'Final finding.'
  const request = worker(t, () => Response.json({
    id: '2411.12345', title: 'Paper', summary, upvotes: 42, numTotalModels: 5
  }))
  const path = '/hf/papers/2411.12345'
  const html = await (await request(path)).text()
  const parts = discord(html)
  assert.match(card(parts).description, /5 models · 42 upvotes/)
  assert.ok(parts[1].content.endsWith('…'))
  assert.ok(Buffer.byteLength(html.match(/<script id="discord:component-embed"[^>]*>(.*?)<\/script>/)[1]) > 2850)
  assert.match(parts.at(-1).content, /arxiv.org\/pdf\/2411.12345/)
  assert.equal(html.split('</script>').length, 2)
  for (const page of [html, await (await request(path, slackbot)).text()]) {
    assert.match(page, /property="og:description" content="[^"]*Final finding\."/)
  }
})

test('Hub aliases follow one move within the same API and inaccessible pages fail closed', async t => {
  const request = worker(t, url => {
    const move = location => new Response(null, {status: 307, headers: {location}})
    switch (url.pathname) {
      case '/api/datasets/old': return move('/api/datasets/owner/new?expand=siblings')
      case '/api/datasets/owner/new': return Response.json({private:false,id:'owner/new',likes:1})
      case '/api/datasets/evil': return move('https://bad.example/api/datasets/owner/new')
      case '/api/datasets/switch': return move('/api/models/owner/new')
      case '/api/datasets/private': return Response.json({private:true,id:'owner/new'})
      case '/api/datasets/disabled': return Response.json({private:false,disabled:true,id:'owner/new'})
      case '/api/spaces/owner/private': return Response.json({private:false,visibility:'protected',id:'owner/private'})
      case '/api/datasets/large': return Response.json({private:false,id:'owner/new',description:'x'.repeat(200000)})
      default: return new Response('unavailable',{status:429})
    }
  })
  const parts = discord(await (await request('/hf/datasets/old')).text())
  assert.match(card(parts).description, /new · owner/)
  assert.equal(request.calls.length, 2)
  assert.ok(request.calls[1].searchParams.has('expand','private'))
  assert.ok(!request.calls[1].searchParams.has('expand','siblings'))
  for (const path of ['datasets/evil','datasets/switch','datasets/private','datasets/disabled','datasets/large','spaces/owner/private','datasets/absent']) {
    const res = await request('/hf/' + path)
    assert.equal(res.status, 307)
    assert.equal(res.headers.get('Location'), 'https://huggingface.co/' + path)
  }
  assert.equal(request.calls.length, 9)
  assert.ok(request.calls.every(url => url.origin === 'https://huggingface.co'))
})

test('Hub collections omit private items, profiles handle 404s and unsupported scripts stay readable', async t => {
  const request = worker(t, url => {
    switch (url.pathname) {
      case '/api/collections/org/examples': return Response.json({
        owner: { name: 'org' }, title: 'Examples', private: false,
        items: [{ id: 'hidden/internal', private: true }, { id: 'org/sample', private: false, type: 'model' }]
      })
      case '/api/users/jane/overview': return Response.json({ user: 'jane', fullname: 'Jane Doe', numModels: 4, numSpaces: 2 })
      case '/api/organizations/Acme/overview': return Response.json({ name: 'Acme', fullname: 'Acme Inc.', numDatasets: 42 })
      case '/api/spaces/lab/test': return Response.json({
        private: false, id: 'lab/test', sdk: 'static', cardData: { title: '測試空間', short_description: 'Public demo' }
      })
      default: return new Response(null, {status:404})
    }
  })
  const collection = await (await request('/hf/collections/org/examples')).text()
  assert.match(card(discord(collection)).description, /sample/)
  assert.doesNotMatch(collection, /hidden|internal/)
  const preview = async path => discord(await (await request('/hf/' + path)).text())
  assert.match(card(await preview('jane')).description, /Profile · Jane Doe · @jane/)
  assert.match(card(await preview('Acme')).description, /Organization · Acme Inc.*42 datasets/s)
  const text = JSON.stringify(await preview('spaces/lab/test'))
  assert.match(text, /測試空間/)
  assert.doesNotMatch(text, /card\/v5/)
})

test('Hub posts embed only public media and blog posts keep their own covers', async t => {
  const request = worker(t, ({ pathname }) => {
    if (pathname === '/blog/example') return new Response('<meta property="og:title" content="A new model"><meta property="og:image" content="https://huggingface.co/blog/assets/cover.png">')
    const props = JSON.stringify({socialPost: {
      url:pathname, author:{ name:'lab_test',fullname:'Jane' }, rawContent:'A small speech model.',
      numComments: 13, attachments: [
        { type:'video', url:'https://cdn-uploads.huggingface.co/test.mp4' },
        { type:'image', url:'https://example.com/tracker.png' }
      ]
    }}).replaceAll('"', '&quot;')
    return new Response('<div data-target="SocialPost" data-props="' + props + '"></div>')
  })
  const html = await (await request('/hf/posts/lab_test/123')).text()
  assert.match(html, /A small speech model/)
  assert.match(html, /13 replies/)
  assert.doesNotMatch(html, /tracker.png/)
  assert.equal(discord(html).find(p => p.type === 12).items[0].media.url, 'https://cdn-uploads.huggingface.co/test.mp4')
  const blog = await (await request('/hf/blog/example')).text()
  assert.ok(blog.includes('https://huggingface.co/blog/assets/cover.png'))
  assert.ok(blog.includes('A new model'))
})

test('research cards show the original abstract and the matching alphaXiv overview video', async t => {
  const title = 'A study of how to retain a complete and unusually long paper title in a research preview'
  const body = 'Context and observations. '.repeat(49) + 'Final sentence.'
  const mp4 = 'https://explainers.assets.alphaxiv.org/' + 'a'.repeat(64) + '.mp4'
  const request = worker(t, url => {
    const id = url.pathname.split('/').pop()
    if (url.hostname === 'arxiv.org') {
      return new Response(`<head><meta name="citation_arxiv_id" content="${id}">
        <meta name="citation_title" content="${title}">
        <meta name="citation_author" content="Lee, Ana">
        <meta name="citation_date" content="2026/01/29">
        <meta name="citation_abstract" content="${body}"></head>`)
    }
    assert.equal(url.hostname, 'www.alphaxiv.org')
    const video = id === '1706.03762' ? mp4 : mp4.replace('assets.alphaxiv.org', 'assets.alphaxiv.org.example.com')
    return new Response(`<head><meta property="og:url" content="https://www.alphaxiv.org/abs/${id}">
      <meta property="og:image" content="https://api.alphaxiv.org/open-graph/v1/paper/${id}.png?v=2">
      <meta property="og:description" content="Short summary"></head>
      <video src="${video}" aria-label="Video explainer"></video>`)
  })
  await visit(request, '/alpha/overview/1706.03762', 'https://www.alphaxiv.org/overview/1706.03762')
  await visit(request, '/arxiv/pdf/1706.03762v1?page=8', 'https://arxiv.org/pdf/1706.03762v1#page=8')
  assert.equal(request.calls.length, 0)
  const html = await (await request('/alpha/1706.03762')).text()
  const parts = discord(html)
  assert.ok(parts[0].content.includes(title))
  assert.match(parts[0].content, /Ana Lee[\s\S]*29 Jan 2026/)
  assert.equal(parts.find(p => p.type === 12).items[0].media.url, mp4)
  assert.ok(parts.some(p => p.content?.includes(body)))
  assert.match(parts.at(-1).content, /\[PDF\].*\[arXiv\]/)
  assert.ok(html.includes('property="og:video" content="' + mp4 + '"'))
  assert.match(html, /property="og:image" content="https:\/\/api\.alphaxiv\.org\//)
  const { research } = await (await request('/preview', { method: 'POST', body: '/alpha/overview/1706.03762' })).json()
  assert.equal(research.abstract, body)
  assert.equal(research.source, 'https://www.alphaxiv.org/overview/1706.03762')
  assert.ok(research.citation.includes(title))
  assert.equal(request.calls.length, 2)
  const still = await (await request('/arxiv/2601.22040')).text()
  assert.doesNotMatch(still, /example\.com|og:video|Short summary/)
  assert.match(discord(still).find(p => p.type === 12).items[0].media.url, /2601\.22040\.png/)
  const slack = await (await request('/arxiv/2601.22040', slackbot)).text()
  assert.ok(slack.includes(title) && slack.includes(body))
})

test('named alphaXiv papers use only their own record, citation and verified PDF', async t => {
  const id = '2612.video-review-v2'
  const path = '/alpha/' + id
  const source = 'https://www.alphaxiv.org/abs/' + id
  const request = worker(t, url => {
    assert.equal(url.href, source)
    return new Response(`<head>
      <meta property="og:url" content="${source}">
      <meta property="og:image" content="https://api.alphaxiv.org/open-graph/v1/paper/${id}.png?v=2">
      <meta name="citation_pdf_url" content="${source}.pdf">
      <script type="application/ld+json">{"@type":"ScholarlyArticle",
      "headline":"Video review","author":[{"name":"Sam Lee"}],"datePublished":"2026-12-19T00:00:00.000Z",
      "citation":{"identifier":"${id}"},"abstract":"Original abstract."}</script></head>`)
  })
  const link = await request('/link', { method: 'POST', body: source })
  assert.equal(await link.text(), path)
  await visit(request, path, source)
  await visit(request, path + '.pdf?page=3', source + '.pdf#page=3')
  assert.equal(request.calls.length, 0)
  const html = await (await request(path)).text()
  const parts = discord(html, 0xd54258)
  assert.match(parts[0].content, /Video review[\s\S]*Sam Lee[\s\S]*19 Dec 2026/)
  assert.ok(parts.some(p => p.content === '**Abstract**\nOriginal abstract.'))
  assert.equal(parts.at(-1).content, '[PDF](' + source + '.pdf)')
  assert.ok(html.includes('/paper/' + id + '.png'))
  assert.doesNotMatch(html, /arxiv\.org/)
  const { research } = await (await request('/preview', { method: 'POST', body: path + '?page=3' })).json()
  assert.equal(research.citation, 'Sam Lee. Video review. alphaXiv. 19 Dec 2026. ' + source)
  assert.deepEqual(research.resources, [['PDF', source + '.pdf']])
  assert.equal(request.calls.length, 1)
})

test('named alphaXiv previews reject unrelated records and omit unrelated or missing PDFs', async t => {
  const request = worker(t, url => {
    const id = url.pathname.split('/').pop()
    const canonical = id === '2612.wrong-page' ? '2612.other' : id
    const article = id === '2612.wrong-article' ? '2612.other' : id
    const pdf = id === '2612.no-pdf' ? '' : '<meta name="citation_pdf_url" content="https://www.alphaxiv.org/abs/2612.other.pdf">'
    return new Response(`<head><meta property="og:url" content="https://www.alphaxiv.org/abs/${canonical}">
      ${pdf}<script type="application/ld+json">{"@type":"ScholarlyArticle",
      "headline":"Study","citation":{"identifier":"${article}"},"abstract":"Original."}</script></head>`)
  })
  for (const id of ['2612.wrong-page', '2612.wrong-article']) {
    assert.equal((await request('/alpha/' + id)).status, 307)
  }
  for (const id of ['2612.no-pdf', '2612.wrong-pdf']) {
    const { research } = await (await request('/preview', { method: 'POST', body: '/alpha/' + id })).json()
    assert.deepEqual(research.resources, [])
    assert.equal(research.abstract, 'Original.')
  }
})

test('long PubMed abstracts use the available Discord space and remain complete in the builder and metadata', async t => {
  const long = '先行研究と結果. '.repeat(280) + 'Final section.'
  const request = worker(t, url => {
    assert.equal(url.hostname, 'www.ebi.ac.uk')
    assert.match(url.searchParams.get('query'), /37063989|PMC10090872/)
    return Response.json({ resultList: { result: [{
      id: '37063989', pmid: '37063989', pmcid: 'PMC10090872', source: 'MED',
      title: 'What did we learn?', authorList: { author: [{ firstName: 'Alex', lastName: 'Lee' }] },
      journalTitle: 'Example Research', pubYear: '2021', citedByCount: 34, hasPDF: 'Y', doi: '10.1234/abc',
      abstractText: '<h4>Aim</h4>Read &lt;carefully&gt;.<h4>Results</h4>' + long
    }] } })
  })
  for (const [path, url] of [['/pubmed/37063989', 'https://pubmed.ncbi.nlm.nih.gov/37063989/'], ['/pmc/PMC10090872', 'https://pmc.ncbi.nlm.nih.gov/articles/PMC10090872/']]) {
    const html = await (await request(path)).text()
    const parts = discord(html)
    assert.match(parts[0].content, /Alex Lee[\s\S]*Example Research[\s\S]*34 citations/)
    assert.ok(parts[1].content.includes('Results: 先行研究'))
    assert.ok(Buffer.byteLength(parts[1].content) > 2000)
    assert.ok(parts[1].content.endsWith('… [Full abstract](' + url + ')'))
    assert.match(parts.at(-1).content, /\[PDF\].*\[DOI\]/)
    assert.ok(html.includes(long))
    const { research } = await (await request('/preview', { method: 'POST', body: path })).json()
    assert.equal(research.abstract, 'Aim: Read <carefully>.\nResults: ' + long)
    assert.match(research.citation, /Alex Lee\. What did we learn\? Example Research\. 2021\. https:\/\/doi.org\/10.1234\/abc/)
  }
})

test('PubMed combines matching NCBI records during Europe PMC outages', async t => {
  const request = worker(t, url => {
    if (url.hostname === 'www.ebi.ac.uk') return new Response('', { status: 503 })
    if (url.hostname === 'eutils.ncbi.nlm.nih.gov') return Response.json({ result: { 42: {
      uid: '42', title: 'Paper', authors: [{ name: 'Author TL' }], fulljournalname: 'Journal',
      pubtype: ['Systematic Review'], articleids: [{ idtype: 'doi', value: '10.1098/rsos.221550' }]
    } } })
    assert.equal(url.hostname, 'www.ncbi.nlm.nih.gov')
    return Response.json([{ source: 'PubMed', documents: [{ id: '42', passages: [
      { infons: { type: 'title' }, text: 'Paper' }, { infons: { type: 'abstract' }, text: 'All the findings.' }
    ] }] }])
  })
  const parts = discord(await (await request('/pubmed/42')).text())
  assert.match(parts[0].content, /Author TL[\s\S]*Systematic Review[\s\S]*Journal/)
  assert.match(parts[1].content, /All the findings/)
  assert.match(parts[2].content, /doi\.org\/10.1098/)
})

test('DOI records preserve JATS abstracts and use only matching data for missing fields', async t => {
  const request = worker(t, url => {
    if (url.hostname === 'api.crossref.org') {
      const doi = url.pathname.slice('/works/'.length)
      return Response.json({ message: {
        DOI: doi, title: ['Example'], 'container-title': ['Journal'], issued: { 'date-parts': [[2023, 4]] },
        author: [{ given: 'T', family: 'Lee' }], 'is-referenced-by-count': 2, 'reference-count': 23,
        abstract: doi.endsWith('full') ? '<jats:p>Here is <jats:italic>everything</jats:italic>.</jats:p>' : ''
      } })
    }
    assert.equal(url.hostname, 'www.ebi.ac.uk')
    return Response.json({ resultList: { result: [{ title: 'Example', doi: '10.1234/other', abstractText: 'Wrong body.' }] } })
  })
  const parts = discord(await (await request('/doi/10.1234/full')).text())
  assert.match(parts[0].content, /T Lee[\s\S]*Apr 2023[\s\S]*2 citations · 23 references/)
  assert.match(parts[1].content, /Here is everything\./)
  assert.equal(request.calls.length, 1)
  assert.doesNotMatch(await (await request('/doi/10.1234/missing')).text(), /Wrong body/)
})

test('DataCite software and versioned preprints retain the requested edition', async t => {
  const request = worker(t, url => {
    if (url.hostname === 'api.crossref.org') return new Response('', { status: 404 })
    if (url.hostname === 'api.datacite.org') return Response.json({ data: { attributes: {
      doi: '10.5281/zenodo.3727209', titles: [{title: 'Project'}], publisher: 'Zenodo',
      types: { resourceTypeGeneral: 'Software' }, descriptions: [{ descriptionType: 'Abstract', description: 'Release notes.' }], version: '2.1'
    } } })
    assert.equal(url.hostname, 'api.biorxiv.org')
    const server = url.pathname.split('/')[2]
    return Response.json({ collection: ['1','2'].map(version => ({
      server, doi: '10.1101/2019.12.19.881896', version, title: 'Edition ' + version,
      authors: 'Jim; Jane', abstract: 'Results ' + version, published: '10.1234/published'
    })) })
  })
  const software = discord(await (await request('/doi/10.5281/zenodo.3727209')).text())
  assert.match(software[0].content, /Software[\s\S]*Zenodo[\s\S]*Version 2.1/)
  assert.match(software[1].content, /Release notes/)
  for (const server of ['biorxiv','medrxiv']) {
    const path = '/' + server + '/10.1101/2019.12.19.881896'
    const html = await (await request(path + 'v1.full.pdf')).text()
    assert.match(discord(html)[1].content, /Results 1/)
    assert.match(html, /Published version/)
    assert.doesNotMatch(html, /Edition 2/)
    assert.match(discord(await (await request(path)).text())[1].content, /Results 2/)
  }
})

test('Internet Archive links offer only available formats and public OpenReview notes keep the abstract', async t => {
  const request = worker(t, url => {
    if (url.hostname === 'archive.org') {
      const identifier = url.pathname.split('/').pop()
      return Response.json({ metadata: {
        identifier, title: 'Book', creator: ['Alice', 'Bob'], imagecount: '201', description: ['One', 'Two'],
        'access-restricted-item': identifier === 'limited' ? 'true' : 'false'
      }, files: [
        { name: 'book.pdf', format: 'Text PDF' }, { name: 'private.epub', format: 'EPUB', private: 'true' },
        { name: '../elsewhere', format: 'DjVuTXT' }
      ] })
    }
    const id = url.searchParams.get('id')
    if (url.hostname === 'api2.openreview.net' && id === 'legacy') return Response.json({ notes: [] })
    const content = { title: 'Review', authors: ['Ana'], abstract: 'Paper body.', pdf: '/pdf?id=' + id }
    return Response.json({ notes: [{ id, readers: [id === 'unavailable' ? 'private' : 'everyone'],
      content: id === 'legacy' ? content : Object.fromEntries(Object.entries(content).map(([k, value]) => [k, {value}]))
    }] })
  })
  const parts = discord(await (await request('/archive/book')).text())
  assert.match(parts[0].content, /Alice, Bob[\s\S]*201 scans/)
  assert.equal(parts[1].content, 'One\n\nTwo')
  assert.equal(parts.at(-1).content, '[PDF](https://archive.org/download/book/book.pdf)')
  assert.doesNotMatch(await (await request('/archive/limited')).text(), /download\//)
  for (const id of ['legacy', 'example']) {
    assert.match(discord(await (await request('/openreview/' + id)).text())[1].content, /Paper body/)
  }
  const unavailable = await request('/openreview/unavailable')
  assert.equal(unavailable.status, 307)
  assert.equal(unavailable.headers.get('Location'), 'https://openreview.net/forum?id=unavailable')
})

test('research cards give both translations and the original abstract space in Discord', async t => {
  const abstract = 'English source text. '.repeat(84).trim()
  const request = worker(t, url => {
    if (url.hostname === 'translate.googleapis.com') {
      assert.equal(url.searchParams.get('q'), abstract)
      return Response.json([[[url.searchParams.get('tl') === 'sv' ? 'Svenska ord. '.repeat(150) : 'Otro idioma. '.repeat(150)]]])
    }
    assert.equal(url.hostname, 'api.crossref.org')
    return Response.json({message: {DOI: '10.1234/long', title: ['Test'], abstract}})
  })
  const html = await (await request('/sv,es/doi/10.1234/long')).text()
  assert.match(discord(html)[1].content, /Svenska ord[\s\S]*Otro idioma[\s\S]*Original\nEnglish source text[\s\S]*Full abstract/)
  assert.ok(html.includes(abstract))
})

test('pinned papers never borrow an unversioned abstract from alphaXiv', async t => {
  const request = worker(t, url => {
    if (url.hostname === 'arxiv.org') return new Response('', { status: 503 })
    return new Response(`<head>
      <meta name="citation_arxiv_id" content="1706.03762">
      <meta name="citation_pdf_url" content="https://pdfs.assets.alphaxiv.org/1706.03762v1.pdf">
      <meta name="citation_title" content="Early title">
      <script type="application/ld+json">{"@type":"ScholarlyArticle","citation":{"identifier":"1706.03762"},"abstract":"Later results"}</script></head>`)
  })
  const response = await request('/alpha/1706.03762v1')
  assert.equal(response.status, 307)
  assert.equal(response.headers.get('Location'), 'https://www.alphaxiv.org/abs/1706.03762v1')
  assert.equal((await request('/alpha/1706.03762')).status, 200)
})

test('citations identify the selected revision even with a published DOI', async t => {
  const request = worker(t, url => {
    if (url.hostname === 'www.alphaxiv.org') return new Response('', {status: 404})
    if (url.hostname === 'arxiv.org') return new Response(`<head>
      <meta name="citation_arxiv_id" content="1706.03762v1">
      <meta name="citation_title" content="Example">
      <meta name="citation_doi" content="10.1234/other">
      <meta name="citation_abstract" content="First edition"></head>`)
    return Response.json({ collection: ['1', '2'].map(version => ({
      server: 'medrxiv', doi: '10.1101/2020.09.09.20191205', version, title: 'Paper', abstract: 'Edition ' + version
    })) })
  })
  for (const [path, url] of [
    ['/arxiv/pdf/1706.03762v1?page=8', 'https://arxiv.org/abs/1706.03762v1'],
    ['/medrxiv/10.1101/2020.09.09.20191205v1.full', 'https://www.medrxiv.org/content/10.1101/2020.09.09.20191205v1'],
    ['/medrxiv/10.1101/2020.09.09.20191205v2', 'https://www.medrxiv.org/content/10.1101/2020.09.09.20191205v2']
  ]) {
    const { research } = await (await request('/preview', { method: 'POST', body: path })).json()
    assert.ok(research.citation.endsWith(url), research.citation)
    assert.ok(research.resources.some(([label]) => label === 'DOI'))
  }
})

test('an original language request keeps a long abstract intact', async t => {
  const abstract = 'Each observation. '.repeat(124) + 'Final sentence.'
  const request = worker(t, url => {
    if (url.hostname === 'translate.googleapis.com') return Response.json([[], null, 'en'])
    return Response.json({message: {DOI: '10.1234/paper', title: ['Test'], abstract}})
  })
  const html = await (await request('/en/doi/10.1234/paper')).text()
  assert.equal(discord(html)[1].content, '**Abstract**\n' + abstract)
  assert.equal(request.calls.length, 2)
})

test('DOI enrichment keeps publication notices alongside the matching abstract', async t => {
  const notices = ['Retracted Publication', 'Retraction of Publication', 'Expression of Concern', 'Published Erratum']
  const request = worker(t, url => {
    if (url.hostname === 'api.crossref.org') return Response.json({message: {
      DOI: url.pathname.slice('/works/'.length), title: ['Paper'], type: 'journal-article'
    }})
    const doi = url.searchParams.get('query').split('"')[1]
    return Response.json({resultList: {result: [{
      doi, title: 'Paper', abstractText: 'Summary.', pubTypeList: {pubType: ['Journal Article', notices[doi.at(-1)]]}
    }]}})
  })
  for (const [index, notice] of notices.entries()) {
    const path = '/doi/10.1234/notice' + index
    const {research} = await (await request('/preview', {method: 'POST', body: path})).json()
    assert.equal(research.abstract, 'Summary.')
    assert.equal(research.publication_type, notice)
    assert.ok(research.citation.includes('[' + notice + ']'))
    assert.ok(discord(await (await request(path)).text())[0].content.includes(notice))
  }
})

test('pinned papers use only version-specific titles and authors', async t => {
  const request = worker(t, url => url.hostname === 'arxiv.org'
    ? new Response(`<head><meta property="og:url" content="https://arxiv.org/abs/1706.03762v1">
      <meta property="og:title" content="Early title"><meta property="og:description" content="First edition"></head>`)
    : new Response(`<head><meta name="citation_arxiv_id" content="1706.03762">
      <meta name="citation_pdf_url" content="https://pdfs.assets.alphaxiv.org/1706.03762v1.pdf">
      <script type="application/ld+json">{"@type":"ScholarlyArticle","citation":{"identifier":"1706.03762"},
      "headline":"Later title","author":[{"name":"New author"}]}</script></head>`))
  const {research} = await (await request('/preview', {method: 'POST', body: '/alpha/1706.03762v1'})).json()
  assert.equal(research.title, 'Early title')
  assert.deepEqual(research.authors, [])
  assert.doesNotMatch(research.citation, /New author|Later title/)
})

test('the full record and citation retain retraction notices', async t => {
  const request = worker(t, () => Response.json({resultList: {result: [{
    source: 'PMC', pmcid: 'PMC7', title: 'Test paper', abstractText: 'Summary.',
    pubTypeList: {pubType: ['Journal Article', 'Retracted Publication']}
  }]}}))
  const {research} = await (await request('/preview', {method: 'POST', body: '/pmc/PMC7'})).json()
  assert.equal(research.kind, 'PubMed Central')
  assert.equal(research.publication_type, 'Retracted Publication')
  assert.match(research.citation, /Retracted Publication/)
})

test('abstract lookups retry failed requests but cache confirmed empty results', async t => {
  const request = worker(t, url => {
    if (url.hostname === 'api.crossref.org') return Response.json({message: {DOI: '10.1234/empty', title: ['No abstract yet']}})
    if (url.hostname === 'www.ebi.ac.uk' && url.searchParams.get('query').startsWith('EXT_ID')) {
      return Response.json({resultList: {result: [{id: '42', pmid: '42', source: 'MED', title: 'No abstract yet'}]}})
    }
    if (url.hostname === 'www.ebi.ac.uk' && url.searchParams.get('query') === 'PMCID:PMC7') {
      return Response.json({resultList: {result: [{pmcid: 'PMC7', title: 'No abstract available'}]}})
    }
    if (url.pathname.endsWith('/PMC7/unicode')) return new Response(
      '[Error] : No result can be found. <BR><HR><B> - https://www.ncbi.nlm.nih.gov/research/bionlp/RESTful/',
      {headers: {'Content-Type': 'text/html'}}
    )
    return new Response('', {status: 503})
  }, () => {
    const open = caches.open.bind(caches)
    caches.open = async name => {
      const cache = await open(name)
      const put = cache.put.bind(cache)
      cache.put = (key, response) => response.headers.get('cache-control') === 'public, max-age=60'
        ? Promise.resolve()
        : put(key, response)
      return cache
    }
  })
  for (const path of ['/doi/10.1234/empty', '/pubmed/42']) {
    const before = request.calls.length
    for (let n = 0; n < 2; n++) assert.match((await (await request(path)).text()), /No abstract yet/)
    assert.equal(request.calls.length - before, 4)
  }
  const before = request.calls.length
  for (let n = 0; n < 2; n++) assert.match(await (await request('/pmc/PMC7')).text(), /No abstract available/)
  assert.equal(request.calls.length - before, 2)
})

test('BioC alone retains the PMC front matter and orders numbered authors', async t => {
  const request = worker(t, url => {
    if (url.hostname !== 'www.ncbi.nlm.nih.gov') return new Response('', {status: 503})
    return Response.json([{source: 'PMC', documents: [{id: '7', passages: [
      {infons: {type: 'front', 'article-id_pmc': '7', 'article-id_pmid': '42', 'article-id_doi': '10.1234/abc',
        year: '2021', name_10: 'surname:Lee;given-names:Alex', name_2: 'surname:Han;given-names:Pat'}, text: 'Example'},
      {infons: {type: 'abstract'}, text: 'The result.'}
    ]}]}])
  })
  const {research} = await (await request('/preview', {method: 'POST', body: '/pmc/PMC7'})).json()
  assert.deepEqual(research.authors, ['Pat Han', 'Alex Lee'])
  assert.equal(research.date, '2021')
  assert.ok(research.citation.endsWith('https://doi.org/10.1234/abc'))
  assert.deepEqual(research.resources[0], ['PubMed', 'https://pubmed.ncbi.nlm.nih.gov/42/'])
})

test('research cards link the source for bracketed titles and keep structured JATS headings', async t => {
  const request = worker(t, () => Response.json({message: {
    DOI: '10.1234/structured', title: ['[Observations A_B].'],
    abstract: '<jats:title>Abstract:</jats:title><jats:sec><jats:title>Background</jats:title><jats:p>Here.</jats:p></jats:sec>' +
      '<jats:sec><jats:title>Methods</jats:title><jats:p>Measure <jats:italic>x</jats:italic>.</jats:p></jats:sec>'
  }}))
  const parts = discord(await (await request('/doi/10.1234/structured')).text())
  assert.ok(parts[0].content.startsWith('## \\[Observations A\\_B\\].\n-# [DOI](https://doi.org/10.1234/structured)'))
  assert.equal(parts[1].content, '**Abstract**\nBackground: Here.\nMethods: Measure x.')
})

test('citations refer to the record and clicks keep the selected page', async t => {
  const request = worker(t, () => Response.json({metadata: {identifier: 'book', title: 'Book'}}))
  const path = '/archive/book/page/n3/mode/2up'
  const {research} = await (await request('/preview', {method: 'POST', body: path})).json()
  assert.equal(research.source, 'https://archive.org/details/book/page/n3/mode/2up')
  assert.ok(research.citation.endsWith('https://archive.org/details/book'))
})
