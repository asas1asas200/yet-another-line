import assert from 'node:assert/strict'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { after, test } from 'node:test'

import { endAll, run } from './command.mjs'

const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'check-command-'))
after(() => fs.rmSync(dir, { recursive: true }))
const log = (name) => path.join(dir, `${name}.log`)
const read = (file) => fs.readFileSync(file, 'utf8')

/** The state of the process whose id is in the file `pid`. */
function stateOf(pid) {
  const id = read(pid).trim()
  assert.match(id, /^\d+$/)
  try {
    return /^State:\s+(\S)/m.exec(read(`/proc/${id}/status`))[1]
  } catch {
    return 'gone'
  }
}
/** Gone, or dead and only not yet waited for by whoever took it in. */
const ENDED = /^(gone|Z|X)$/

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

test('a command that outruns its limit is ended with all it started, what will not end too', async () => {
  const pids = ['child', 'apart'].map((name) => path.join(dir, name))
  // The children ignore the order to end, so that only the killing ends them; one is in a session
  // of its own, as the browser tests' server is.
  const child = (pid) => `sh -c "trap '' TERM; echo \\$\\$ >${pid}; while :; do sleep 0.05; done" &`
  const script = `trap '' TERM; ${child(pids[0])} setsid ${child(pids[1])} wait; while :; do sleep 0.05; done`
  const result = await run(['sh', '-c', script], { log: log('hangs'), limit: 1, grace: 0.3 })
  assert.equal(result.passed, false)
  assert.equal(result.outran, true)
  assert.match(read(result.log), /did not end within its limit of 1 s, and was ended/)
  assert.ok(result.seconds < 10, `${result.seconds}`)
  for (const pid of pids) assert.match(stateOf(pid), ENDED)
})

test('what a command that was ended leaves running is ended too, before it is told of', async () => {
  const pid = path.join(dir, 'left')
  // It ends as it is told to, and its child, in a session of its own as a Bench's programs are, not.
  const child = `setsid sh -c "trap '' TERM; echo \\$\\$ >${pid}; while :; do sleep 0.05; done" &`
  const result = await run(['sh', '-c', `${child} wait`], {
    log: log('left'),
    limit: 1,
    grace: 0.3,
  })
  assert.equal(result.outran, true)
  assert.match(stateOf(pid), ENDED)
})

test('a command that gives way does so with its session too, where Linux shares by session', async (t) => {
  const group = '/proc/self/autogroup'
  if (!fs.existsSync(group)) return t.skip('this Linux knows no groups of a session')
  // As many as a check starts at once.
  const all = Array.from({ length: 12 }, (_, at) =>
    run(['sh', '-c', `nice; cat ${group}`], { log: log(`nice-${at}`), limit: 60, nice: 7 }),
  )
  for (const { log: file } of await Promise.all(all)) {
    assert.match(read(file), /^7\n\/autogroup-\d+ nice 7\n$/)
  }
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
