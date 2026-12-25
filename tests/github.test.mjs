import assert from 'node:assert/strict'
import { test } from 'node:test'
import { fixture, site } from './site.mjs'

const pages = JSON.parse(fixture('github.json'))
const axum = 'https://github.com/tokio-rs/axum'
const moves = {
  '/tokio-rs/axum/issues/2435': '/tokio-rs/axum/pull/2435',
  '/BurntSushi/ripgrep/pull/1000': '/BurntSushi/ripgrep/issues/1000',
  '/old/name/issues/1000': '/BurntSushi/ripgrep/issues/1000',
  '/old/axum/pull/2435/files': '/tokio-rs/axum/pull/2435/files',
  '/swiftlang/swift/blob/release/5.10/docs': '/swiftlang/swift/tree/release/5.10/docs'
}

function web(url, request) {
  const page = pages[url.host + url.pathname + url.search]
  const move = request.headers.get('accept') === 'text/html' && moves[url.pathname]
  if (move) return new Response(null, { status: 302, headers: { Location: 'https://github.com' + move } })
  if (!page) return new Response('Not Found', { status: 404 })
  const isFragment = /page_data|hovercard|timeline_focused_item|threads|partials|_sidebar/.test(url.pathname)
  assert.equal(request.headers.get('x-requested-with'), isFragment ? 'XMLHttpRequest' : null)
  if (page.startsWith('{') && !isFragment && url.host === 'github.com') assert.equal(request.headers.get('accept'), 'application/json')
  return new Response(page)
}

const flat = parts => parts.flatMap(part => part.components ? flat(part.components) : [part])

async function preview(t, url, options = { web }) {
  const { read, calls } = await site(t, options)
  const { status, body } = await read('/preview', {}, { method: 'POST', body: url })
  assert.equal(status, 200, url)
  const parts = flat(JSON.parse(body).component.components)
  const buttons = parts.filter(part => part.url).map(({ label, url }) => `[${label}](${url})`).join(' · ')
  return { calls, buttons, alt: parts.find(part => part.items)?.items[0].description, texts: parts.map(part => part.content).filter(Boolean) }
}

const cases = {
  [axum + '/pull/2435']: [
    'tokio-rs/axum · Pull request #2435 · Merged · @takkuumi · Upgrade tokio-tungstenite to 0.21 · 17 Dec 2023\nmain ← ws\nMotivation\nAxum dependencies http 1.0.0',
    '+5 −3 · 4 files · 3 commits · 6 comments'
  ],
  'https://github.com/BurntSushi/ripgrep/issues/1000': [
    'BurntSushi/ripgrep · Issue #1000 · Completed · @infinity0 · Release a new version · 3 Aug 2018\nHi, please release', 'question · 8 comments'
  ],
  'https://github.com/rust-lang/rust/issues/44930': [
    'Issue #44930 · Completed · @aturon · Tracking issue for RFC 2137', '29 Sep 2017', 'A-FFI · B-RFC-approved · 170 comments'
  ],
  [axum + '/pull/2244#discussion_r1341618452']: [
    '@waynr · axum/src/json.rs · line 157 · 29 Sep 2023\nOkay, fair enough.\n\n+    ///\n+    /// An example where', '+    /// bytes.'
  ],
  'https://github.com/rust-lang/rust/pull/109999#discussion_r1159682196': [
    'rust-lang/rust · Comment on #109999 · @m-ou-se · compiler/rustc_session/src/options.rs · 6 Apr 2023\nIs it a problem to just keep'
  ],
  'https://github.com/microsoft/TypeScript/pull/66041#discussion_r5023816927': [
    'Comment on #66041 · @Copilot · tsc/internal/ls/autoimport/import_adder.go · line 390 · 22 Dec 2026\nFor a renamed re-export (Internal as Person), the direct', '+				return false'
  ],
  'https://github.com/react/react/pull/28643#pullrequestreview-1960762302': ['react/react · Pull request #28643 · @kassens · Approved · 26 Mar 2024'],
  'https://github.com/rust-lang/rust': [
    'rust-lang/rust\nEmpowering everyone', '122K stars · 16.2K forks · 7.2K contributors · 1.6K watchers · Apache-2.0 · MIT · Rust 90.8% · HTML 6.2%', '160 releases · 352.9K commits · 5K+ open issues · 1.6K open PRs'
  ],
  'https://github.com/sindresorhus': ['@sindresorhus · Sindre Sorhus\nFull-Time Open-Sourcerer. Focused on Swift & JavaScript.', '1.1K public repos · 85.3K followers'],
  'https://github.com/vercel': ['@vercel · Vercel\nAgentic infrastructure for every app and agent.\n\n248 public repos · 32.9K followers'],
  'https://github.com/vercel/next.js/releases/tag/v16.0.0-canary.1': ['Pre-release · @nextjs-bot · v16.0.0-canary.1 · 10 Oct 2025\nCore Changes'],
  'https://github.com/torvalds/linux/releases/tag/v6.9': ['torvalds/linux · Tag · v6.9\nLinux 6.9'],
  'https://github.com/orgs/community/discussions/5272': [
    'Discussion #5272 · @mik2 · Show tags in network graph · 24 Aug 2021\nThe network graph view', 'Answered · 1 comment'
  ],
  [axum + '/commit/2f585ac9b770360c32da28d02f4460d1706419ed']: [
    'Commit 2f585ac · @takkuumi · Upgrade tokio-tungstenite to 0.21 (#2435) · 18 Dec 2023\n', '+- **change:** Update tokio-tungstenite to 0.21', 'axum/CHANGELOG.md · +5 −3 · 4 files'
  ],
  [axum + '/compare/axum-v0.7.4...axum-v0.7.5']: ['Compare · axum-v0.7.4 → axum-v0.7.5\n', '.github/workflows/CI.yml · 24 commits · 85 files'],
  [axum + '/pull/2435/files#diff-75b1551ef8a04f62139a37a08fbdbeeda76bd7a7dc055571b10e369a61d8bf1dR11']: ['Pull request #2435 · Files · axum/CHANGELOG.md\n', 'Line 11 · +2 −0'],
  'https://github.com/swiftlang/swift/tree/release/5.10/docs': ['swiftlang/swift · release/5.10 · docs/\nABI/\nCppInteroperability/', '117 entries'],
  'https://gist.github.com/karpathy/a4166c7fe253700972fcbc77e4ea32c5': ['karpathy · Gist · pg-pong.py · Lines 1–12 of 20 · 30 May 2016\nTraining a Neural Network', 'import numpy as np']
}

for (const [url, wanted] of Object.entries(cases)) {
  test('a saved page gives a full preview of ' + url.slice(8), async t => {
    const { alt } = await preview(t, url)
    for (const text of wanted) assert.ok(alt.includes(text), text + '\n--- is not in ---\n' + alt)
  })
}

test('a pull request asks four small fragments and links its parts', async t => {
  const { calls, buttons } = await preview(t, axum + '/pull/2435/commits')
  const part = 'github.com/tokio-rs/axum/pull/2435/page_data/'
  assert.deepEqual(calls.sort(), ['description', 'diffstat', 'header', 'tab_counts'].map(name => part + name))
  assert.equal(buttons, `[Pull request #2435](${axum}/pull/2435/commits) · [Diff](${axum}/pull/2435/files) · [Commits](${axum}/pull/2435/commits) · [tokio-rs/axum](${axum})`)
})

test('a repository says what it is and links its tabs and first chapter', async t => {
  const rust = 'https://github.com/rust-lang/rust'
  const { texts, buttons } = await preview(t, rust)
  assert.equal(texts[0], `## [rust](${rust})\n-# rust-lang · GitHub · Apache-2.0 · MIT\nEmpowering everyone to build reliable and efficient software.`)
  assert.equal(buttons, `[160 releases](${rust}/releases) · [5K+ issues](${rust}/issues) · [1.6K PRs](${rust}/pulls) · [Quick Start](${rust}#quick-start)`)
})

test('a link that GitHub redirects shows the page where it ends', async t => {
  const pull = await preview(t, axum + '/issues/2435')
  assert.ok(pull.alt.includes('Pull request #2435 · Merged') && pull.buttons.includes(`[Diff](${axum}/pull/2435/files)`))
  assert.ok((await preview(t, 'https://github.com/BurntSushi/ripgrep/pull/1000')).alt.includes('Issue #1000 · Completed'))
  assert.ok((await preview(t, 'https://github.com/old/name/issues/1000')).alt.includes('BurntSushi/ripgrep · Issue #1000 · Completed'))
  assert.ok((await preview(t, 'https://github.com/swiftlang/swift/blob/release/5.10/docs')).alt.includes('docs/\nABI/'))
  assert.ok((await preview(t, 'https://github.com/old/axum/pull/2435/files')).alt.includes('Pull request #2435 · Files · axum/CHANGELOG.md'))
})

test('a card shows what was found, whatever the link asked for', async t => {
  const review = '/tokio-rs/axum/pull/2435/partials/reviews/7'
  const empty = '<div id="pullrequestreview-7"><a class="author" href="/ada">ada</a> reviewed <relative-time datetime="2024-01-01T00:00:00Z"></div>'
  const { read } = await site(t, { web: (url, request) => url.pathname === review ? new Response(empty) : web(url, request) })
  const card = async path => {
    const { body } = await read(path, { 'User-Agent': 'Discordbot/2.0' })
    const [, address, alt] = body.toString().match(/og:image" content="([^"]+)">\n.*?og:image:alt" content="([^"]+)/)
    return { alt, png: (await read(address.replaceAll('&amp;', '&'), { 'User-Agent': 'Discordbot/2.0' })).body }
  }
  for (const [asked, shown, words] of [
    ['/gh/tokio-rs/axum/pr/2435?pullrequestreview-7', '/gh/tokio-rs/axum/pr/2435', 'Pull request #2435 · Merged'],
    ['/gh/BurntSushi/ripgrep/i/1000?issuecomment-1', '/gh/BurntSushi/ripgrep/i/1000', 'Issue #1000 · Completed'],
    ['/gh/tokio-rs/axum/pr/2244/files?r1341618452', '/gh/tokio-rs/axum/pr/2244?discussion_r1341618452', 'json.rs · line 157']
  ]) {
    const [found, wanted] = [await card(asked), await card(shown)]
    assert.ok(found.alt.includes(words), found.alt)
    assert.ok(found.png.length > 1000 && found.png.equals(wanted.png), asked)
  }
})

test('a comparison needs only one of its two pages', async t => {
  const range = '/compare/axum-v0.7.4...axum-v0.7.5'
  const only = part => ({ web: (url, request) => url.pathname.endsWith(part) ? web(url, request) : new Response('', { status: 503 }) })
  assert.ok((await preview(t, axum + range, only('.diff'))).alt.includes('axum-v0.7.4 → axum-v0.7.5\n'))
  assert.ok((await preview(t, axum + range, only('v0.7.5'))).alt.endsWith('24 commits · 85 files'))
})

test('a pull request in a merge queue is open', async t => {
  const queued = async (url, request) => new Response((await web(url, request).text()).replace('"MERGED"', '"QUEUED"'))
  assert.ok((await preview(t, axum + '/pull/2435', { web: queued })).alt.includes('Pull request #2435 · Open · @takkuumi'))
})

test('a preview survives missing side fragments', async t => {
  const only = part => ({ web: (url, request) => url.pathname.endsWith(part) ? web(url, request) : new Response('', { status: 503 }) })
  const { alt } = await preview(t, axum + '/pull/2435', only('/header'))
  assert.equal(alt, 'tokio-rs/axum · Pull request #2435 · Merged · @takkuumi · Upgrade tokio-tungstenite to 0.21 · 17 Dec 2023\nmain ← ws\n\n3 commits')
})
