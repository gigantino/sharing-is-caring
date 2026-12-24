import { DurableObject } from 'cloudflare:workers'

export class PublicPost extends DurableObject {
  alarm() {
    return this.ctx.storage.deleteAll()
  }
}
