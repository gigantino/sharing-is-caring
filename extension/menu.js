import { shorten } from './parser.js'

const site = 'https://sharing.sh'
let queue = Promise.resolve()

async function copy(text) {
  try {
    await chrome.offscreen.createDocument({
      url: 'copy.html', reasons: ['CLIPBOARD'], justification: 'Copy the link selected in the context menu.'
    })
    if (!await chrome.runtime.sendMessage({ text })) throw Error('Copy failed')
  } finally {
    await chrome.offscreen.closeDocument()
  }
}

function show(text, title) {
  chrome.action.setBadgeText({ text })
  chrome.action.setTitle({ title })
}

async function share(link) {
  try {
    const path = await shorten(link, site)
    if (!path) return show('N/A', 'Unsupported link')
    await copy(site + path)
    show('✓', 'Sharing link copied')
    fetch(site + '/preview', { method: 'POST', body: path, credentials: 'omit' }).catch(() => {})
  } catch {
    show('!', 'Could not copy this link')
  }
}

chrome.runtime.onInstalled.addListener(() => {
  chrome.contextMenus.create({ id: 'copy', title: 'Copy sharing.sh link', contexts: ['link', 'page'] })
})

chrome.contextMenus.onClicked.addListener(info => {
  queue = queue.then(() => share(info.linkUrl || info.pageUrl)).then(() => setTimeout(show, 3000, '', 'Copy with sharing.sh'))
  return queue
})
