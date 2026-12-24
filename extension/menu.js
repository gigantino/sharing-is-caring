import { shorten } from './parser.js'

const origin = 'https://sharing.sh'
let clear
let queue = Promise.resolve()

async function copy(text) {
  if (!await chrome.offscreen.hasDocument()) {
    await chrome.offscreen.createDocument({
      url: 'copy.html', reasons: ['CLIPBOARD'], justification: 'Copy the link selected in the context menu.'
    })
  }
  try {
    if (!await chrome.runtime.sendMessage({ text })) throw Error('Copy failed')
  } finally {
    await chrome.offscreen.closeDocument()
  }
}

function show(badge, title) {
  clearTimeout(clear)
  chrome.action.setBadgeText({ text: badge })
  chrome.action.setTitle({ title })
  clear = setTimeout(() => {
    chrome.action.setBadgeText({ text: '' })
    chrome.action.setTitle({ title: 'Copy with sharing.sh' })
  }, 3000)
}

async function share(url) {
  try {
    const path = await shorten(url.startsWith(origin + '/') ? url.slice(origin.length) : url, origin)
    if (!path) return show('N/A', 'Unsupported link')
    await copy(origin + path)
    show('✓', 'Sharing link copied')
    fetch(origin + '/preview', { method: 'POST', body: path, credentials: 'omit' }).catch(() => {})
  } catch {
    show('!', 'Could not copy this link')
  }
}

chrome.runtime.onInstalled.addListener(() => {
  chrome.contextMenus.removeAll(() => chrome.contextMenus.create({
    id: 'copy', title: 'Copy sharing.sh link', contexts: ['link', 'page']
  }))
})

chrome.contextMenus.onClicked.addListener(info => {
  queue = queue.then(() => share(info.linkUrl || info.pageUrl))
  return queue
})
