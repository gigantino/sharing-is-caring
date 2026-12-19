import init, { resolve_input, shorten } from './links.js'

const origin = 'https://sharing.sh'
let ready, clear, latest = 0
let writing = Promise.resolve()

chrome.runtime.onInstalled.addListener(() => {
  chrome.contextMenus.removeAll(() => chrome.contextMenus.create({
    id: 'copy', title: 'Copy sharing.sh link', contexts: ['link', 'page']
  }))
})

async function copy(text, operation) {
  if (operation !== latest) return
  if (navigator.clipboard?.writeText) return navigator.clipboard.writeText(text)
  if (!await chrome.offscreen.hasDocument()) {
    await chrome.offscreen.createDocument({
      url: 'copy.html', reasons: ['CLIPBOARD'], justification: 'Copy the link selected in the context menu.'
    })
  }
  try {
    if (operation !== latest) return
    if (!await chrome.runtime.sendMessage({ text })) throw Error('Copy failed')
  } finally {
    await chrome.offscreen.closeDocument()
  }
}

function status(label, title) {
  clearTimeout(clear)
  chrome.action.setBadgeText({ text: label })
  chrome.action.setTitle({ title })
  clear = setTimeout(() => {
    chrome.action.setBadgeText({ text: '' })
    chrome.action.setTitle({ title: 'Copy with sharing.sh' })
  }, 3000)
}

async function share(url) {
  const operation = ++latest
  try {
    await (ready ??= init())
    if (operation !== latest) return
    const input = url.startsWith(origin + '/') ? url.slice(origin.length) : url
    let path = shorten(input)
    if (!path) {
      const body = resolve_input(input)
      if (!body) return status('N/A', 'Unsupported link')
      const result = await fetch(origin + '/link', { method: 'POST', body, credentials: 'omit', redirect: 'error' })
      if (!result.ok) throw Error('Unavailable')
      path = shorten(await result.text())
      if (!path) throw Error('Unsupported link')
    }
    const write = writing.then(() => copy(origin + path, operation))
    writing = write.catch(() => {})
    await write
    if (operation !== latest) return
    status('✓', 'Sharing link copied')
    await fetch(origin + '/preview', { method: 'POST', body: path, credentials: 'omit', redirect: 'error' }).catch(() => {})
  } catch {
    if (operation === latest) status('!', 'Could not copy this link')
  }
}

chrome.contextMenus.onClicked.addListener(info => share(info.linkUrl || info.pageUrl))
