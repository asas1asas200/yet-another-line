import assert from 'node:assert/strict'
import { test } from 'node:test'
import { setTimeout as sleep } from 'node:timers/promises'

import { machineRoom, pool } from './pool.mjs'

/** Runs `count` jobs of `ms` each and says the most that ran at once, and their order. */
async function atOnce(count, options, ms = 20) {
  let running = 0
  let highest = 0
  const order = []
  await pool(
    Array.from({ length: count }, (_, at) => ({ at })),
    {
      tick: 1,
      apart: () => 0,
      room: () => true,
      ...options,
      start: async ({ at }) => {
        order.push(at)
        highest = Math.max(highest, ++running)
        await sleep(ms)
        running -= 1
      },
    },
  )
  return { highest, order }
}

test('the least run at once whatever the machine says, in their order', async () => {
  const { highest, order } = await atOnce(7, { least: 2, most: 5, room: () => false })
  assert.equal(highest, 2)
  assert.deepEqual(order, [0, 1, 2, 3, 4, 5, 6])
})

test('more run while the machine has room, up to the most', async () => {
  const { highest } = await atOnce(12, { least: 2, most: 5 })
  assert.equal(highest, 5)
})

test('a job that takes more leaves room for fewer beside it', async () => {
  const { highest } = await atOnce(8, { least: 4, most: 8, room: () => false, takes: () => 2 })
  assert.equal(highest, 2)
})

test('above the least, each starts once the one before it had its time, not together', async () => {
  const started = []
  await pool([80, 20, 80, 0], {
    ...{ least: 1, most: 4, room: () => true, tick: 5, apart: (ms) => ms },
    start: async () => {
      started.push(performance.now())
      await sleep(400)
    },
  })
  const gaps = started.slice(1).map((at, index) => at - started[index])
  assert.ok(gaps[0] >= 79 && gaps[1] >= 19 && gaps[1] < 79 && gaps[2] >= 79, `${gaps}`)
})

test('a job that is not ready is passed over until it is', async () => {
  const order = []
  let built = false
  const jobs = [
    { name: 'waits', ready: () => built },
    { name: 'first' },
    { name: 'second', ready: () => true },
  ]
  await pool(jobs, {
    ...{ least: 1, most: 1, room: () => false, tick: 1 },
    start: async ({ name }) => {
      order.push(name)
      if (name === 'second') setTimeout(() => (built = true), 10)
    },
  })
  assert.deepEqual(order, ['first', 'second', 'waits'])
})

test('after an interrupt the running ones end and no other starts', async () => {
  const ended = []
  let stopped = false
  await pool([1, 2, 3], {
    ...{ least: 2, most: 2, room: () => true, tick: 1, stopped: () => stopped },
    start: async (job) => {
      await sleep(5)
      stopped = true
      ended.push(job)
    },
  })
  assert.deepEqual(ended, [1, 2])
})

test('the machine has room by its processors, its memory and the space for Benches', () => {
  // user nice system idle iowait irq softirq steal, in ticks, summed over the processors.
  let times = [0, 0, 0, 0, 0, 0, 0, 0]
  let available = 8 * 2 ** 20
  let blocks = 5 * 2 ** 18
  let at = 0
  let lacks
  const room = machineRoom({
    busy: 0.75,
    free: 2 ** 31,
    spare: 2 ** 32,
    stat: () => `cpu  ${times.join(' ')} 0 0\ncpu0 1 2 3\n`,
    memory: () => `MemTotal:       16000000 kB\nMemAvailable:   ${available} kB\n`,
    disk: () => ({ bavail: blocks, bsize: 4096 }),
    now: () => at,
    lacks: (what) => (lacks = what),
  })
  const over = (ms, add) => {
    lacks = undefined
    at += ms
    times = times.map((time, index) => time + add[index])
    return room()
  }
  assert.equal(over(1000, [90, 0, 5, 5, 0, 0, 0, 0]), false, 'busy at 95 percent')
  assert.equal(lacks, undefined, 'nothing else is wanting')
  assert.equal(over(100, [0, 0, 0, 100, 0, 0, 0, 0]), false, 'too soon to look again')
  assert.equal(over(1000, [30, 0, 10, 60, 0, 0, 0, 0]), true, 'mostly idle')
  assert.equal(over(1000, [20, 75, 5, 0, 0, 0, 0, 0]), true, 'nice work gives way')
  available = 2 ** 20
  assert.equal(over(1000, [0, 0, 0, 100, 0, 0, 0, 0]), false, 'too little memory')
  assert.equal(lacks, 'less than 2 GiB of memory is available')
  available = 8 * 2 ** 20
  blocks = 2 ** 18
  assert.equal(over(1000, [0, 0, 0, 100, 0, 0, 0, 0]), false, 'too little space')
  assert.match(lacks, /^less than 4 GiB is free in \//)
  assert.equal(over(1000, [90, 0, 5, 5, 0, 0, 0, 0]), false, 'busy, and too little space')
  assert.equal(lacks, undefined, 'the processors are what it waits for')
})
