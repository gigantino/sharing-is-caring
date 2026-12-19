const { test } = require('node:test')
const assert = require('node:assert/strict')

async function fixture(t) {
  t.mock.timers.enable({ apis: ['Date'], now: 1000 })
  const { PostCache } = await import('../widget/posts.js')
  const rows = new Map()
  const tasks = []
  const loads = []
  const state = {
    storage: {
      get: key => rows.get(key),
      put: (key, value) => rows.set(key, value),
      setAlarm: when => rows.set('alarm', when),
      deleteAll: () => rows.clear()
    },
    waitUntil: p => tasks.push(p)
  }
  const start = () => new PostCache(state, () => {
    const task = Promise.withResolvers()
    loads.push(task)
    return task.promise
  })
  return { start, loads, tasks, rows }
}

const full = { tweet: { id_str: '123', user: { screen_name: 'alice' }, favorite_count: 7 } }

test('a copy and simultaneous crawler share one load and later regions get the saved public post', async t => {
  const { start, loads, rows } = await fixture(t)
  const cache = start()
  const pending = [cache.read('123'), cache.read('123')]
  await Promise.resolve()
  assert.equal(loads.length, 1)
  loads[0].resolve(full)
  const [a, b] = await Promise.all(pending)
  assert.deepEqual(a, b)
  assert.equal(a.tweet.edge_until, 301000)
  assert.equal(rows.get('alarm'), 301000)
  t.mock.timers.tick(100_000)
  assert.deepEqual(await start().read('123'), a)
  assert.equal(loads.length, 1)
})

test('active posts refresh in the background without extending an old copy past its deadline', async t => {
  const { start, loads, tasks, rows } = await fixture(t)
  const cache = start()
  const first = cache.read('123')
  await Promise.resolve()
  loads[0].resolve(full)
  const initial = await first
  t.mock.timers.tick(181_000)
  assert.deepEqual(await cache.read('123'), initial)
  assert.deepEqual(await cache.read('123'), initial)
  assert.equal(loads.length, 2)
  loads[1].resolve({ tweet: { ...full.tweet, favorite_count: 9 } })
  await Promise.all(tasks)
  t.mock.timers.tick(120_000)
  await cache.alarm()
  assert.equal((await cache.read('123')).tweet.favorite_count, 9)
  t.mock.timers.tick(181_000)
  const expired = cache.read('123')
  await Promise.resolve()
  assert.equal(loads.length, 3)
  loads[2].resolve({ status: 503 })
  assert.equal((await expired).status, 503)
  await cache.alarm()
  assert.equal(rows.size, 0)
})

test('unavailable posts purge the saved copy and partial recoveries stay uncached', async t => {
  const { start, loads, tasks, rows } = await fixture(t)
  const cache = start()
  const first = cache.read('123')
  await Promise.resolve()
  loads[0].resolve(full)
  await first
  t.mock.timers.tick(190_000)
  await cache.read('123')
  loads[1].resolve({ status: 404 })
  await Promise.all(tasks)
  assert.equal(rows.has('post'), false)
  const next = cache.read('123')
  await Promise.resolve()
  loads[2].resolve({ tweet: { ...full.tweet, recovered: true } })
  assert.ok((await next).tweet.recovered)
  assert.equal(rows.has('post'), false)
})
