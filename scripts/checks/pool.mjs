// Runs the tests side by side, each a process of its own: as many as the machine has room for.

import fs from 'node:fs'
import os from 'node:os'
import { setTimeout as sleep } from 'node:timers/promises'

/** How often the pool looks whether the machine has room, in milliseconds. */
const TICK = 250

/**
 * Runs `jobs`, in their order, and resolves once all ended. A job whose `ready` does not say yes
 * yet is passed over until it does. They run at once whatever the machine says until they take
 * `least` in all, each what `takes` says of it, and more, `most` of them, while `room` says that it
 * has room, each as many milliseconds after the last one started as `apart` says of that one: most
 * tests wait for a window or a program most of their time, so that a machine that ran one a core
 * would stand idle, and a test on real Wine takes several cores as it starts, so that many started
 * at once would outlast each other's waits. `start` runs one job and resolves as it ended; none
 * starts once `stopped` says that an interrupt came.
 */
export async function pool(jobs, options) {
  const { least, most, room, start } = options
  const { takes = () => 1, apart = () => 1000, stopped = () => false, tick = TICK } = options
  const waiting = [...jobs]
  const running = new Set()
  let taken = 0
  let next = 0
  while (running.size > 0 || (waiting.length > 0 && !stopped())) {
    while (running.size < most && !stopped()) {
      const at = waiting.findIndex((job) => job.ready?.() ?? true)
      if (at < 0) break
      if (taken >= least && (performance.now() < next || !room())) break
      const [job] = waiting.splice(at, 1)
      next = performance.now() + apart(job)
      taken += takes(job)
      const one = Promise.resolve(start(job))
      const ended = one.finally(() => {
        running.delete(ended)
        taken -= takes(job)
      })
      running.add(ended)
    }
    const look = new AbortController()
    await Promise.race([
      ...running,
      sleep(tick, undefined, { signal: look.signal }).catch(() => {}),
    ])
    look.abort()
  }
}

/**
 * Whether the machine has room for one more test, asked again and again: less than `busy` of its
 * processors' time went, over the last second or more, to work that is not nice, which gives way;
 * more than `free` bytes of its memory are available; and more than `spare` bytes are free where
 * the tests have their Benches, as one that installs an Environment from nothing writes 630 MB
 * there. Other work on the machine counts too. More tests at once are done no sooner, as the
 * processors are busy then, and some fail that pass otherwise. `lacks` hears what else is wanting
 * while the processors have time to spare.
 */
export function machineRoom({
  busy = 0.75,
  free = 2 ** 31,
  spare = 2 ** 32,
  stat = () => fs.readFileSync('/proc/stat', 'utf8'),
  memory = () => fs.readFileSync('/proc/meminfo', 'utf8'),
  disk = () => fs.statfsSync(os.tmpdir()),
  now = () => performance.now(),
  lacks = () => {},
} = {}) {
  let last = { at: now(), ...processors(stat()) }
  let used = 0
  return () => {
    const at = now()
    if (at - last.at >= 1000) {
      const next = processors(stat())
      used = (next.busy - last.busy) / Math.max(1, next.all - last.all)
      last = { at, ...next }
    }
    if (used >= busy) return false
    const available = Number(/^MemAvailable:\s+(\d+) kB$/m.exec(memory())?.[1] ?? 0) * 1024
    const { bavail, bsize } = disk()
    if (available <= free) lacks(`less than ${free / 2 ** 30} GiB of memory is available`)
    else if (bavail * bsize <= spare)
      lacks(`less than ${spare / 2 ** 30} GiB is free in ${os.tmpdir()}`)
    else return true
    return false
  }
}

/** The processors' time in all and what of it went to work that is not nice, from `/proc/stat`. */
function processors(stat) {
  // user, nice, system, idle, iowait, irq, softirq, steal; what follows counts in user and nice.
  const times = /^cpu +(.*)$/m.exec(stat)[1].split(' ').slice(0, 8).map(Number)
  const [user, , system, , , irq = 0, softirq = 0, steal = 0] = times
  return { busy: user + system + irq + softirq + steal, all: times.reduce((a, b) => a + b, 0) }
}
