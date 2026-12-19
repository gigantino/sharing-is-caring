let recent

export function preview(path) {
  if (recent?.path === path && recent.expires > Date.now()) return recent.request
  const request = fetch('/preview', {
    method: 'POST', body: path, keepalive: true, credentials: 'omit', referrerPolicy: 'no-referrer'
  }).then(async response => {
    if (!response.ok) return
    const { component } = await response.json()
    if (component?.type === 17 && component.components?.length) return component
  }).catch(() => undefined)
  recent = { path, request, expires: Date.now() + 30000 }
  request.then(component => {
    if (!component && recent?.request === request) recent = undefined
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
    } else {
      const anchor = element('a')
      anchor.textContent = label || address
      anchor.href = link || address
      anchor.target = '_blank'
      anchor.rel = 'noopener noreferrer'
      target.append(anchor)
    }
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
