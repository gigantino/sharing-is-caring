let recent

export function preview(path) {
  if (recent?.path === path && recent.expires > Date.now()) return recent.request
  const request = fetch('/preview', {
    method: 'POST', body: path, keepalive: true, credentials: 'omit', referrerPolicy: 'no-referrer'
  }).then(async response => {
    if (!response.ok) return
    const data = await response.json()
    if (data.component?.type === 17 && data.component.components?.length) return data
  }).catch(() => undefined)
  recent = { path, request, expires: Date.now() + 30000 }
  request.then(data => {
    if (!data && recent?.request === request) recent = undefined
  })
  return request
}

function element(tag, css) {
  const part = document.createElement(tag)
  if (css) part.className = css
  return part
}

function relative(time) {
  const age = Number(time) - Date.now() / 1000
  for (const [unit, seconds] of [['year', 31536000], ['month', 2592000], ['day', 86400], ['hour', 3600], ['minute', 60]]) {
    if (Math.abs(age) >= seconds) return new Intl.RelativeTimeFormat('en').format(Math.trunc(age / seconds), unit)
  }
  return 'just now'
}

function outward(label, url) {
  const anchor = element('a')
  anchor.textContent = label
  anchor.href = url
  anchor.target = '_blank'
  anchor.rel = 'noopener noreferrer'
  return anchor
}

function inline(row, line) {
  const markup = /\\(.)|\[([^\]]+)\]\((https?:\/\/[^\s]+?)\)|<(https?:\/\/[^>\s]+)>|<t:(\d+):R>|\*\*/g
  let target = row, end = 0
  for (const match of line.matchAll(markup)) {
    const [token, escaped, label, link, address, time] = match
    target.append(line.slice(end, match.index))
    end = match.index + token.length
    if (escaped) target.append(escaped)
    else if (time) target.append(relative(time))
    else if (token === '**') {
      if (target === row) {
        target = element('strong')
        row.append(target)
      } else target = row
    } else target.append(outward(label || address, link || address))
  }
  target.append(line.slice(end))
}

function message(text) {
  if (text.startsWith('```') && text.endsWith('\n```')) {
    const code = element('pre')
    code.textContent = text.slice(text.indexOf('\n') + 1, -4)
    return code
  }
  const block = element(text.startsWith('>>> ') ? 'blockquote' : 'div')
  for (const line of text.replace(/^>>> /, '').split('\n')) {
    const row = element(line.startsWith('## ') ? 'h3' : line.startsWith('-# ') ? 'small' : 'div')
    inline(row, line.replace(/^(##|-#) /, '').replace(/^- /, '• '))
    block.append(row)
  }
  return block
}

function attachment(item) {
  const url = new URL(item.media.url, location.origin)
  const local = url.origin === location.origin && /^\/(card|media)\//.test(url.pathname)
  if (!local && url.protocol !== 'https:') throw new Error('Unsupported media')
  const video = /\.mp4$/i.test(url.pathname)
  const node = element(video ? 'video' : 'img')
  if (video) {
    node.controls = true
    node.playsInline = true
    node.preload = 'metadata'
    node.setAttribute('aria-label', item.description || 'Video')
  } else {
    node.referrerPolicy = 'no-referrer'
    node.alt = item.description || ''
  }
  node.src = url.href
  return node
}

export function previewCard(component) {
  const card = element('article', 'discord')
  card.style.borderLeftColor = '#' + component.accent_color.toString(16).padStart(6, '0')
  for (const part of component.components) {
    if (part.type === 10) card.append(message(part.content))
    if (part.type === 1) {
      const buttons = element('nav', 'buttons')
      buttons.append(...part.components.map(button => outward(button.label, button.url)))
      card.append(buttons)
    }
    if (part.type === 9) {
      const byline = element('div', 'byline')
      const body = element('div')
      body.append(...part.components.map(item => message(item.content)))
      byline.append(body, attachment(part.accessory))
      card.append(byline)
    }
    if (part.type === 12) {
      const gallery = element('div', 'gallery')
      gallery.append(...part.items.map(attachment))
      card.append(gallery)
    }
  }
  return card
}

export function researchRecord(paper) {
  const record = element('article', 'record')
  function line(tag, text, css) {
    if (!text) return
    const node = element(tag, css)
    node.textContent = text
    record.append(node)
    return node
  }
  line('small', [paper.kind, paper.publication_type, paper.date].filter(Boolean).join(' · '))
  line('h3', paper.title)
  if (paper.authors.length > 12) {
    const group = element('details')
    const summary = element('summary')
    summary.textContent = paper.authors.slice(0, 3).join(', ') + ' + ' + (paper.authors.length - 3) + ' more'
    group.append(summary, paper.authors.join(', '))
    record.append(group)
  } else {
    line('p', paper.authors.join(', '), 'authors')
  }
  line('p', paper.venue)
  const links = element('nav')
  links.setAttribute('aria-label', 'Sources')
  for (const [label, url] of [['Original', paper.source], ...paper.resources]) {
    if (label !== 'Original' && url === paper.source) continue
    links.append(outward(label, url))
  }
  record.append(links)
  if (paper.abstract) {
    line('h4', paper.kind === 'Internet Archive' ? 'Description' : 'Abstract')
    line('p', paper.abstract, 'abstract')
  }
  line('p', paper.topics.filter(Boolean).join(' · '))
  line('p', paper.facts.join(' · '))
  line('h4', 'Citation')
  line('p', paper.citation, 'citation')
  return record
}
