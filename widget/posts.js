const lifetime = 300_000
const refreshWindow = 120_000

export class PostCache {
  constructor(state, load) {
    this.state = state
    this.load = load
    this.retryAfter = 0
  }

  async read(id) {
    const saved = await this.state.storage.get('post')
    const now = Date.now()
    const hit = saved?.tweet.id_str === id && saved.expires > now
    if (!hit || (saved.expires - now <= refreshWindow && now >= this.retryAfter)) {
      if (!this.pending) {
        this.retryAfter = now + 30_000
        this.pending = this.update(id).finally(() => { this.pending = undefined })
        this.state.waitUntil(this.pending)
      }
      if (!hit) return this.pending
    }
    return { tweet: { ...saved.tweet, edge_until: saved.expires } }
  }

  async update(id) {
    const result = await this.load(id)
    const { tweet, status } = result
    const storage = this.state.storage
    if (status === 404 || status === 410) await storage.deleteAll()
    if (tweet && !tweet.recovered && tweet.id_str === id && !tweet.user?.protected) {
      const expires = Date.now() + lifetime
      await storage.setAlarm(expires)
      await storage.put('post', { tweet, expires })
      return { tweet: { ...tweet, edge_until: expires } }
    }
    return result
  }

  async alarm() {
    const saved = await this.state.storage.get('post')
    if (saved && saved.expires > Date.now()) await this.state.storage.setAlarm(saved.expires)
    else await this.state.storage.deleteAll()
  }
}
