import assert from 'node:assert/strict'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { after, test } from 'node:test'
import { setTimeout as sleep } from 'node:timers/promises'

import { endAll, run } from './command.mjs'

const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'check-command-'))
after(() => fs.rmSync(dir, { recursive: true }))
const log = (name) => path.join(dir, `${name}.log`)
const read = (file) => fs.readFileSync(file, 'utf8')

test('a command passes by its exit status, and its log holds what it printed', async () => {
  const shell = (script, name, more) =>
    run(['sh', '-c', script], { log: log(name), limit: 60, ...more })
  const [good, bad, gone, apart] = await Promise.all([
    shell('echo out; echo err >&2; echo "in $PLACE"', 'good', {
      env: { ...process.env, PLACE: 'here' },
    }),
    shell('echo broken; exit 3', 'bad'),
    run(['/no/such/program'], { log: log('gone'), limit: 60 }),
    shell('echo said; echo note >&2', 'apart', { out: log('apart.out') }),
  ])
  assert.equal(good.passed, true)
  assert.equal(read(good.log), 'out\nerr\nin here\n')
  assert.equal(bad.passed, false)
  assert.equal(read(bad.log), 'broken\n')
  assert.equal(gone.passed, false)
  assert.match(read(gone.log), /does not start: .*ENOENT/)
  assert.equal(read(log('apart.out')), 'said\n')
  assert.equal(read(apart.log), 'note\n')
})

test('a command that outruns its limit is ended with its children, one that will not end too', async () => {
  const pid = path.join(dir, 'child')
  // The child ignores the order to end, so that only the killing ends it.
  const script = `trap '' TERM; sh -c "trap '' TERM; echo \\$\\$ >${pid}; while :; do sleep 0.05; done" & wait; while :; do sleep 0.05; done`
  const result = await run(['sh', '-c', script], { log: log('hangs'), limit: 0.5, grace: 0.3 })
  assert.equal(result.passed, false)
  assert.equal(result.outran, true)
  assert.match(read(result.log), /did not end within its limit of 0\.5 s, and was ended/)
  assert.ok(result.seconds < 10, `${result.seconds}`)
  const child = read(pid).trim()
  // It goes, or is dead and only not yet waited for by whoever took it in: at once, but for a busy
  // machine.
  const state = () => {
    try {
      return /^State:\s+(\S)/m.exec(read(`/proc/${child}/status`))[1]
    } catch {
      return 'gone'
    }
  }
  for (let tries = 0; tries < 100 && !/^(gone|Z|X)$/.test(state()); tries += 1) await sleep(50)
  assert.match(state(), /^(gone|Z|X)$/)
})

test('an interrupt ends every command that runs', async () => {
  const both = ['one', 'two'].map((name) => run(['sleep', '30'], { log: log(name), limit: 60 }))
  setTimeout(endAll, 50)
  for (const result of await Promise.all(both)) {
    assert.equal(result.passed, false)
    assert.ok(result.seconds < 10)
    assert.match(read(result.log), /ended by SIGTERM/)
  }
})
