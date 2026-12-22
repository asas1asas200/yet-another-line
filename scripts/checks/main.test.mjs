import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { after, test } from 'node:test'

import { isRead } from './kept.mjs'
import { STATIC_BUILD, TESTS, partsOf } from './parts.mjs'

const target = fs.mkdtempSync(path.join(os.tmpdir(), 'check-main-'))
after(() => fs.rmSync(target, { recursive: true }))

/** A check of this checkout with a target directory of its own, in which nothing passed before. */
function check(args, env = {}) {
  const ran = spawnSync('node', ['scripts/checks/main.mjs', ...args], {
    env: { ...process.env, CARGO_TARGET_DIR: target, YA_LINE_CHECK_JOBS: '', ...env },
    encoding: 'utf8',
  })
  return { status: ran.status, out: ran.stdout, said: ran.stderr }
}

/** The parts and the tests a plan names. */
function planned(args) {
  const { status, out, said } = check([...args, '--plan'])
  assert.equal(status, 0, said)
  const [parts, named] = out.split('The tests, each a process of its own:\n')
  const names = (lines) =>
    lines
      .split('\n')
      .filter((line) => line.startsWith('  '))
      .map((line) => line.trim())
  return { parts: names(parts).map((line) => line.split(', after:')[0]), tests: names(named) }
}

test('the quick check makes no static build and runs no file of tests on real Wine', () => {
  const { parts, tests } = planned([])
  assert.ok(parts.includes('rust lints') && parts.includes(TESTS), parts.join(', '))
  assert.ok(!parts.includes(STATIC_BUILD))
  assert.ok(tests.includes('cli'))
  assert.ok(!tests.some((line) => line.startsWith('tray:') || line === 'tray'))
  assert.ok(tests.includes("the crates' unit tests, and their other test programs"))
})

test('the whole check leaves nothing out, and tests the static build', () => {
  const { parts, tests } = planned(['--whole'])
  assert.deepEqual(
    planned([]).parts.filter((part) => !parts.includes(part)),
    [],
  )
  assert.ok(parts.includes(STATIC_BUILD))
  assert.ok(tests.includes('tray, against the static binary'), tests.join('\n'))
  assert.ok(!tests.some((line) => line.includes('leaving out')))
})

test('tests asked for by name run with the builds they need, and nothing else', () => {
  const { parts, tests } = planned(['--test', 'tray', 'cli::one_of_them'])
  assert.deepEqual(tests, ['cli: one_of_them', 'tray'])
  assert.ok(parts.includes('stand-in build') && parts.includes(TESTS), parts.join(', '))
  // ya-line's own tests need no window.
  assert.ok(!parts.some((part) => part.startsWith('launcher') || part.includes('lints')))
  assert.ok(planned(['--test', 'launcher/flow']).parts.includes('launcher build'))
  assert.ok(planned(['--static', '--test', 'tray']).parts.includes(STATIC_BUILD))
})

test('the changes since a base select tests, also when none of them is a new file', () => {
  const { status, out, said } = check(['--changed', 'HEAD', '--plan'])
  assert.equal(status, 0, said)
  assert.match(out, /the changes since HEAD select: /)
  assert.match(out, /^scripts\/check --changed HEAD would run:$/m)
})

test('a check beside another of the checkout is refused', (t) => {
  if (process.getuid() === 0) return t.skip('root is refused for being root')
  // Taken here, or held already by the check that runs this.
  fs.mkdirSync('target', { recursive: true })
  const lock = fs.openSync('target/check.lock', 'a')
  spawnSync('flock', ['--nonblock', '3'], { stdio: ['ignore', 'ignore', 'ignore', lock] })
  const { status, out, said } = check(['--test', 'cli'])
  fs.closeSync(lock)
  assert.equal(status, 2, out)
  assert.match(said, /another check runs in this checkout/)
  assert.deepEqual(fs.readdirSync(target), [])
})

test('what the parts of the quick check open of the checkout is among what they read', () => {
  const parts = partsOf({ target, messages: path.join(target, 'messages') })
  const read = (name, files) => {
    const { reads } = parts.find((part) => part.name === name)
    assert.deepEqual(
      files.filter((file) => !isRead(file, reads)),
      [],
      name,
    )
  }
  for (const { name, reads, commands } of parts) {
    if (reads && commands)
      read(
        name,
        commands.flat().filter((word) => /^[\w.-]+\/.*\w$/.test(word)),
      )
  }
  // The packaging checks open what their own lists name.
  const source = (name) => fs.readFileSync(`packaging/check/src/${name}.rs`, 'utf8')
  const strings = (text) => [...text.matchAll(/"([^"\n]+)"/g)].map((found) => found[1])
  const lists = [
    ...source('inputs').matchAll(/^pub const (SOURCES|REDIRECTS): [^=]* = \[$([^\]]*)\];$/gm),
  ]
  assert.deepEqual(
    lists.map(([, name]) => name),
    ['SOURCES', 'REDIRECTS'],
  )
  const [manifest] = strings(/^pub const MANIFEST: .*$/m.exec(source('runtime'))[0])
  read('packaging checks', [manifest, ...lists.flatMap(([, , list]) => strings(list))])
})

test('what it cannot do it refuses before it does anything', () => {
  for (const [args, reason, env] of [
    [['--test'], /^usage: /],
    [['--static'], /^usage: /],
    [['--whole', '--test', 'tray'], /^usage: /],
    [['tray'], /^usage: /],
    [['--no-such'], /--no-such.*\nusage: /s],
    [['--test', 'tray', 'no_such'], /^no test file of ya-line: no_such$/m],
    [[], /YA_LINE_CHECK_JOBS is "none"/, { YA_LINE_CHECK_JOBS: 'none' }],
  ]) {
    const { status, out, said } = check(args, env)
    assert.equal(status, 2, `${args.join(' ')}: ${out}${said}`)
    assert.match(said, reason)
  }
  assert.deepEqual(fs.readdirSync(target), [])
})
