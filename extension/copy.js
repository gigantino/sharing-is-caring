chrome.runtime.onMessage.addListener(({ text }, sender, respond) => {
  if (sender.id !== chrome.runtime.id || !text?.startsWith('https://sharing.sh/')) return
  const field = document.querySelector('textarea')
  field.value = text
  field.select()
  respond(document.execCommand('copy'))
  field.value = ''
})
