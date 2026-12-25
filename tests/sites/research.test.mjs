import { cases, meta } from '../cases.mjs'

const article = data =>
  `<script type="application/ld+json">${JSON.stringify({ '@type': 'ScholarlyArticle', ...data })}</script>`
const alpha = 'https://www.alphaxiv.org/abs/'
const overview = 'https://api.alphaxiv.org/open-graph/v1/paper/'
const mp4 = 'https://explainers.assets.alphaxiv.org/' + 'a'.repeat(64) + '.mp4'
const long = 'Context and observations. '.repeat(49) + 'Final sentence.'
const paper = meta({
  citation_arxiv_id: '1706.03762', citation_title: 'A complete paper title', citation_author: 'Lee, Ana',
  citation_date: '2026/01/29', citation_abstract: long
})
const about = video => meta({ 'og:url': alpha + '1706.03762', 'og:image': overview + '1706.03762.png?v=2' }) +
  `<video src="${video}" aria-label="Video explainer"></video>`
const crossref = message => ({ message: { DOI: '10.1234/abc', title: ['Test'], ...message } })
const busyOnce = answer => {
  let asked = 0
  return () => asked++ ? answer : 429
}
const europe = result => ({ resultList: { result: [result] } })

cases('Research', {
  'an arXiv paper shows its abstract and the alphaXiv video about it': {
    web: { 'arxiv.org/*': paper, 'www.alphaxiv.org/*': about(mp4) },
    'click /arxiv/pdf/1706.03762v1?page=8': 'https://arxiv.org/pdf/1706.03762v1#page=8',
    'click /alpha/overview/1706.03762': 'https://www.alphaxiv.org/overview/1706.03762',
    'discord /alpha/1706.03762': [
      'A complete paper title', /Ana Lee[^]*29 Jan 2026/, long, `[${mp4}]`, 'og:video ' + mp4, 'og:image ' + overview,
      /\[PDF\].*\[arXiv\]/
    ],
    'preview /alpha/overview/1706.03762': [
      'abstract ' + long, 'source https://www.alphaxiv.org/overview/1706.03762', /citation .*A complete paper title/
    ],
    'slack /alpha/1706.03762': ['A complete paper title', long],
    asks: { 'arxiv.org': 1, 'www.alphaxiv.org': 1 }
  },
  'a video from another address is replaced by the cover': {
    web: { 'arxiv.org/*': paper, 'www.alphaxiv.org/*': about(mp4.replace('alphaxiv.org', 'alphaxiv.org.example.com')) },
    'discord /arxiv/1706.03762': [`[${overview}1706.03762.png`, '!example.com', '!og:video']
  },
  'a paper that only alphaXiv has keeps its own record and PDF': {
    web: {
      'www.alphaxiv.org/*': meta({
        'og:url': alpha + '2612.review-v2', citation_pdf_url: alpha + '2612.review-v2.pdf'
      }) + article({
        headline: 'Video review', author: [{ name: 'Sam Lee' }], datePublished: '2026-12-19T00:00:00.000Z',
        citation: { identifier: '2612.review-v2' }, abstract: 'Original abstract.'
      })
    },
    'click /alpha/2612.review-v2.pdf?page=3': alpha + '2612.review-v2.pdf#page=3',
    'discord /alpha/2612.review-v2': [
      /Video review[^]*Sam Lee[^]*19 Dec 2026/, 'Original abstract.', `[PDF](${alpha}2612.review-v2.pdf)`, '!arxiv.org/abs/2612'
    ],
    'preview /alpha/2612.review-v2?page=3': [`citation Sam Lee. Video review. alphaXiv. 19 Dec 2026. ${alpha}2612.review-v2`],
    'discord /alpha/2612.other': alpha + '2612.other'
  },
  'a preprint shows the chosen version or the latest': {
    web: {
      'api.biorxiv.org/*': {
        collection: ['1', '2'].map(version => ({
          server: 'bioRxiv', doi: '10.1101/2019.12.19.881896', version, title: 'Edition ' + version, authors: 'Jim; Jane',
          abstract: 'Results ' + version, published: '10.1234/published'
        }))
      }
    },
    'discord /biorxiv/10.1101/2019.12.19.881896v1.full.pdf': ['Results 1', 'Published version', '!Edition 2'],
    'discord /biorxiv/10.1101/2019.12.19.881896': ['Results 2']
  },
  'a paper is asked for once more when its sources are busy': {
    web: {
      'www.ebi.ac.uk/*': 503,
      'eutils.ncbi.nlm.nih.gov/*': busyOnce('PMID- 42\nTI  - Second try\nAB  - It worked.\n')
    },
    'telegram /pubmed/42': ['Second try', 'It worked.']
  },
  'a long PubMed abstract fills Discord and is whole in the record': {
    web: {
      'www.ebi.ac.uk/*': europe({
        id: '37063989', pmid: '37063989', pmcid: 'PMC10090872', source: 'MED', title: 'What did we learn?', doi: '10.1234/abc',
        authorList: { author: [{ firstName: 'Alex', lastName: 'Lee' }] }, citedByCount: 34, hasPDF: 'Y',
        journalInfo: { yearOfPublication: 2021, journal: { title: 'Example Research' } },
        abstractText: '<h4>Aim</h4>Read &lt;carefully&gt;.<h4>Results</h4>' + '先行研究と結果. '.repeat(280) + 'Final section.'
      })
    },
    'discord /pubmed/37063989': [
      /Alex Lee[^]*Example Research[^]*34 citations/, 'Results: 先行研究',
      '… [Full abstract](https://pubmed.ncbi.nlm.nih.gov/37063989/)', /\[PDF\].*\[DOI\]/, 'Final section.'
    ],
    'preview /pmc/PMC10090872': [
      'abstract Aim: Read <carefully>.\nResults: ' + '先行研究と結果. '.repeat(280) + 'Final section.',
      /citation Alex Lee\. What did we learn\? Example Research\..*https:\/\/doi\.org\/10\.1234\/abc/
    ]
  },
  'a DOI takes a missing abstract only from its own record': {
    web: {
      'api.crossref.org/*': ({ pathname }) => crossref({ DOI: pathname.slice('/works/'.length), 'is-referenced-by-count': 2 }),
      'www.ebi.ac.uk/*': europe({
        doi: '10.1234/notice', title: 'Test', abstractText: 'Summary.',
        pubTypeList: { pubType: ['Journal Article', 'Retracted Publication'] }
      })
    },
    'discord /doi/10.1234/notice': ['Retracted Publication', 'Summary.', '2 citations'],
    'preview /doi/10.1234/notice': [/citation .*\[Retracted Publication\]/],
    'discord /doi/10.1234/another': ['Test', '!Summary.', '!Retracted']
  },
  'an archive item offers only the files anyone can download': {
    web: {
      'archive.org/*': ({ pathname }) => ({
        metadata: {
          identifier: pathname.split('/').pop(), title: 'Book', creator: ['Alice', 'Bob'], imagecount: '201',
          description: ['One', 'Two'], 'access-restricted-item': String(pathname.endsWith('limited'))
        },
        files: [{ name: 'book.pdf', format: 'Text PDF' }, { name: 'private.epub', format: 'EPUB', private: 'true' }]
      })
    },
    'discord /archive/book': [
      /Alice, Bob[^]*201 scans/, 'One\n\nTwo', '[PDF](https://archive.org/download/book/book.pdf)', '!EPUB'
    ],
    'discord /archive/limited': ['Book', '!download/'],
    'preview /archive/book/page/n3/mode/2up': ['source https://archive.org/details/book/page/n3/mode/2up']
  },
  'two languages share the card and an abstract already in the language keeps all of it': {
    web: {
      'api.crossref.org/*': crossref({ abstract: long }),
      'translate.googleapis.com/*': ({ searchParams }) =>
        [[[{ sv: 'Svenska ord. ', es: 'Otro idioma. ' }[searchParams.get('tl')]?.repeat(150)]], null, 'en']
    },
    'discord /sv,es/doi/10.1234/abc': [/Svenska ord[^]*Otro idioma[^]*Full abstract/],
    'discord /en/doi/10.1234/abc': [long]
  }
})
