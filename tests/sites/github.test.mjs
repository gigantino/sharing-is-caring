import { deflateSync } from 'node:zlib'
import { cases, embedded, go, image, meta } from '../cases.mjs'

const site = 'https://github.com/'
const sidebar = 'github.com/o/r/_sidebar/'
const graph = 'github.com/o/r/graphs/participation'
const raw = 'raw.githubusercontent.com/o/r/'
const portrait = id => 'https://avatars.githubusercontent.com/u/' + id + '?s=64&extra=ignore'
const about = {
  ownerLogin: 'o', repoName: 'r', repo: { ownerId: 9 }, description: 'A tiny library for 🦀 and 日本語',
  stargazerCount: 5200, forksCount: 1
}
const people = { contributorCount: 4, contributors: [1, 2, 3, 4].map(id => ({ avatarUrl: portrait(id) })) }
const languages = {
  languages: [
    { name: 'Rust', percentage: 80.4, color: '#dea584' },
    { name: 'C++', percentage: 19.6, color: '#f34b7d' }
  ]
}
const commits = times => Buffer.concat([
  Buffer.from('00000008NAK\nPACK\0\0\0\x02\0\0\0\x02', 'latin1'),
  ...times.flatMap(time => {
    const text = `tree 1\nauthor A <a> 5 +0000\ncommitter A <a> ${time} +0000\n\nHello\n`
    return [Buffer.from([0x90 | text.length & 15, text.length >> 4]), deflateSync(text)]
  }),
  Buffer.alloc(20)
])

cases('GitHub repositories', {
  'one lookup feeds every app, and the card survives broken portraits': {
    web: {
      [sidebar + 'about']: about,
      [sidebar + 'contributors']: people,
      [sidebar + 'languages']: languages,
      [graph]: '<polyline points="0,1.0 3,29.0 6,15.0 9,2.0 12,8.0 ">',
      'github.com/o/r': meta({ 'og:url': site + 'o/r' }),
      'avatars.githubusercontent.com/u/1': go('https://example.org/avatar'),
      'avatars.githubusercontent.com/u/2': 'x'.repeat(32769)
    },
    'click /gh/o/r': site + 'o/r',
    'card /gh/o/r': ['5.2K stars · 1 fork · 4 contributors · Rust 80.4% · C++ 19.6%'],
    'discord /github.com/o/r': ['accent #dea584', `## [r](${site}o/r)\n-# o · GitHub\nA tiny library for 🦀 and 日本語`],
    'slack /gh/o/r': ['Rust 80.4%', /twitter:image https:\/\/sharing\.sh\/card\/(?!.*discord)/],
    asks: {
      [sidebar + 'languages']: 1, [graph]: 1, 'avatars.githubusercontent.com/u/1': 1,
      'avatars.githubusercontent.com/u/4': 0, 'example.org': 0, 'api.github.com': 0
    }
  },
  'a young repository shows every commit it has': {
    web: {
      [sidebar + 'about']: { ...about, stargazerCount: 0 },
      [sidebar + 'contributors']: people,
      [sidebar + 'languages']: languages,
      [graph]: '<polyline points="0,1.0 3,1.0 6,29.0 ">',
      'github.com/o/r': embedded({ refInfo: { name: 'main', currentOid: 'ab12' }, commitCount: '2' }),
      'github.com/o/r.git/git-upload-pack': async (_, request) =>
        request.method === 'POST' && /want ab12 filter\n/.test(await request.text()) ? commits([1766600000, 1766700000]) : 400
    },
    'card /gh/o/r': ['1 fork · 4 contributors', `[2 commits](${site}o/r/commits)`],
    asks: { 'github.com/o/r.git/git-upload-pack': 1 }
  },
  'Blood counts as a language, although GitHub does not know it yet': {
    web: {
      [sidebar + 'about']: about,
      [sidebar + 'contributors']: people,
      [sidebar + 'languages']: { languages: [{ name: 'Python', percentage: 100, color: '#3572A5' }] },
      [graph]: '',
      'github.com/o/r': 'workspace.blood',
      [raw + 'HEAD/.gitattributes']: 'gen.blood linguist-generated',
      'api.github.com/repos/o/r/git/trees/HEAD': { tree: [
        { path: 'src', type: 'tree' }, { path: 'src/a.blood', size: 950 }, { path: 'gen.blood', size: 9000 }, { path: 'b.py', size: 50 }
      ] }
    },
    'discord /gh/o/r': ['accent #cf1020', 'Blood 95% · Python 5%'],
    'slack /gh/o/r': ['Blood 95% · Python 5%'],
    asks: { 'api.github.com': 1, [raw + 'HEAD/.gitattributes']: 1 }
  },
  'artwork chosen by the project stays, with the facts beside it': {
    web: {
      [sidebar + 'about']: about,
      [sidebar + 'languages']: languages,
      'github.com/o/r': meta({
        'og:image': 'https://repository-images.githubusercontent.com/42/ab-cd', 'og:image:alt': 'Engine &amp; live preview'
      })
    },
    'discord /gh/o/r': [
      '[https://repository-images.githubusercontent.com/42/ab-cd] Engine & live preview', 'Rust 80.4%', '!/card/'
    ],
    'telegram /gh/o/r': ['og:image https://repository-images.githubusercontent.com/42/ab-cd', '5.2K stars · 1 fork', '!/card/']
  }
})

cases('GitHub code', {
  'one source fetch feeds each selection, Slack and the whole file': {
    web: { [raw + 'dev/cli/a_b.blood']: '\uFEFFnamespace sample;\r\n\r\nfn hello() {\r\n    print("</script>");\r\n}\r\n' },
    [`link ${site}o/r/blob/dev/cli%2Fa_b.blood#L3-L5`]: '/gh/o/r/b/dev/cli/a_b.blood?L3-L5',
    'click /gh/o/r/b/dev/cli/a_b.blood?L3-L5': site + 'o/r/blob/dev/cli/a_b.blood#L3-L5',
    'card /github.com/o/r/blob/dev/cli%2Fa_b.blood?L3-L5': [
      'Lines 3–5 of 5', 'fn hello() {\n    print("</script>");\n}', '!namespace sample'
    ],
    'discord /gh/o/r/b/dev/cli/a_b.blood?L3-L5': [
      `[a_b.blood](${site}o/r/blob/dev/cli/a_b.blood#L3-L5)`, `[Raw](https://${raw}dev/cli/a_b.blood)`,
      `[Blame](${site}o/r/blame/dev/cli/a_b.blood#L3-L5)`, `[History](${site}o/r/commits/dev/cli/a_b.blood)`
    ],
    'slack /gh/o/r/b/dev/cli/a_b.blood?L1': ['twitter:description namespace sample;', '!hello'],
    'card /sv/gh/o/r/b/dev/cli/a_b.blood': ['namespace sample;'],
    asks: { 'raw.githubusercontent.com': 1 }
  },
  'images, binary files and lines beyond the limit say what they are': {
    web: {
      [raw + 'main/image.png']: image,
      [raw + 'main/bad.bin']: 'private\0bytes',
      [raw + 'main/big.c']: 'line\n'.repeat(60000) + 'outside'
    },
    'discord /gh/o/r/b/main/image.png': [`[https://${raw}main/image.png]`],
    'discord /gh/o/r/b/main/bad.bin': ['Binary file', '!private'],
    'discord /gh/o/r/b/main/big.c?L60001': ['Open line 60001 on GitHub', '!outside']
  },
  'text the card cannot draw stays text, other lines are drawn': {
    web: { [raw + 'dev/a.js']: 'const key = "你好世界";\nnext();' },
    'discord /gh/o/r/b/dev/a.js': ['你好世界', '!/card/'],
    'image /card/v6/gh/o/r/b/dev/a.js.png': 404,
    'card /gh/o/r/b/dev/a.js?L2': ['next();']
  },
  'a Gist shows the chosen file, unless it is secret or belongs to someone else': {
    web: {
      'gist.github.com/ada/abcde.json': { public: true, owner: 'ada', files: ['main.rs', 'file name.rs'] },
      'gist.github.com/ada/22222.json': { public: false, owner: 'ada', files: ['main.rs'] },
      'gist.github.com/someone/abcde.json': { public: true, owner: 'ada', files: ['main.rs'] },
      'gist.githubusercontent.com/*': 'one\ntwo\nthree'
    },
    'card /gist/ada/abcde?file-file-name-rs-L2': ['file name.rs · Line 2 of 3', '\ntwo'],
    'discord /gist/ada/22222': 'https://gist.github.com/ada/22222',
    'discord /gist/someone/abcde': 'https://gist.github.com/someone/abcde',
    asks: { 'gist.githubusercontent.com': 1 }
  }
})
