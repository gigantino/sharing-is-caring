export async function load({ send, on }, url, hosts) {
  await send('Network.enable')
  await send('Fetch.enable', { patterns: [{ urlPattern: '*' }] })
  const post = new Promise((resolve, reject) => {
    let page, source
    on('Fetch.requestPaused', ({ requestId, request }) => {
      const target = new URL(request.url)
      const action = target.protocol === 'https:' && hosts.includes(target.host)
        ? send('Fetch.continueRequest', { requestId })
        : send('Fetch.failRequest', { requestId, errorReason: 'BlockedByClient' })
      action.catch(reject)
    })
    on('Network.requestWillBeSent', ({ requestId, request }) => {
      if (request.url === url) page = requestId
    })
    on('Network.responseReceived', ({ requestId, response }) => {
      const data = response.url.startsWith('https://cdn.syndication.twimg.com/tweet-result?')
      if ((requestId === page || data) && response.status >= 400) resolve({ status: response.status })
      else if (data && response.status === 200) source = requestId
    })
    on('Network.loadingFinished', ({ requestId }) => {
      if (requestId === source) send('Network.getResponseBody', { requestId }).then(resolve, reject)
    })
    on('Network.loadingFailed', ({ requestId }) => {
      if (requestId === page || requestId === source) reject(Error('Widget load failed'))
    })
  })
  const navigation = send('Page.navigate', { url }).then(({ errorText }) => {
    if (errorText) throw Error('Widget unavailable')
    return post
  })
  return Promise.race([post, navigation])
}
