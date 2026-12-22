import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { after, test } from 'node:test'

import { Checkout, Kept, Passes, isRead } from './kept.mjs'

const root = fs.mkdtempSync(path.join(os.tmpdir(), 'check-kept-'))
after(() => fs.rmSync(root, { recursive: true }))

const write = (name, text) => {
  const file = path.join(root, name)
  fs.mkdirSync(path.dirname(file), { recursive: true })
  fs.writeFileSync(file, text)
  return file
}

test('the longest prefix decides whether a file is read', () => {
  const reads = { of: ['launcher/', 'docs/doctor.md', ''], not: ['launcher/src-tauri/', 'docs/'] }
  assert.equal(isRead('launcher/src/main.ts', reads), true)
  assert.equal(isRead('launcher/src-tauri/src/lib.rs', reads), false)
  assert.equal(isRead('docs/checks.md', reads), false)
  assert.equal(isRead('docs/doctor.md', reads), true)
  assert.equal(isRead('Cargo.toml', reads), true)
  assert.equal(isRead('Cargo.toml', { of: ['crates/'] }), false)
})

test('the digest follows what is read: contents, names, modes and new files, and nothing else', () => {
  execFileSync('git', ['init', '--quiet', root])
  write('.gitignore', 'made/\n')
  const script = write('src/run', 'one\n')
  write('docs/text.md', 'words\n')
  execFileSync('git', ['-C', root, 'add', '-A'])
  const digest = () => new Checkout(root).digest({ of: ['src/'] })
  let last = digest()
  const changed = (why) => {
    const next = digest()
    assert.notEqual(next, last, why)
    last = next
  }
  const same = (why) => assert.equal(digest(), last, why)

  same('nothing changed')
  fs.utimesSync(script, new Date(0), new Date(0))
  same('only its time changed')
  write('docs/text.md', 'other words\n')
  same('a file it does not read')
  write('made/out', 'built\n')
  same('a file git ignores')
  fs.writeFileSync(script, 'two\n')
  changed('its contents')
  fs.chmodSync(script, 0o755)
  changed('its mode')
  const added = write('src/new', '')
  changed('a new file')
  fs.renameSync(added, path.join(root, 'src/newer'))
  changed('its name')
  fs.rmSync(script)
  changed('a file git tracks that is gone')
})

test('the newest file read is known by its time', () => {
  const at = (seconds) => new Date(seconds * 1000)
  fs.utimesSync(write('src/a', ''), at(1000), at(1000))
  fs.utimesSync(write('src/b', ''), at(2000), at(2000))
  fs.utimesSync(write('src/newer', ''), at(1500), at(1500))
  fs.utimesSync(write('other/c', ''), at(3000), at(3000))
  assert.equal(new Checkout(root).newest({ of: ['src/'] }), 2_000_000)
})

test('what is kept is read again, and a file that does not read is empty', () => {
  const file = path.join(root, 'made/kept.json')
  new Kept(file).write({ a: 1, b: 2 })
  const again = new Kept(file)
  again.write({ b: 3 })
  assert.deepEqual(new Kept(file).entries, { a: 1, b: 3 })
  assert.deepEqual(fs.readdirSync(path.dirname(file)).sort(), ['kept.json', 'out'])
  fs.writeFileSync(file, '{ "a": ')
  assert.deepEqual(new Kept(file).entries, {})
})

/** The parts of a check: a build, the tests, a share of which does not read `front/`, and a lint. */
const PARTS = [
  { name: 'build', reads: { of: ['front/'] }, commands: [['make']], makes: ['made/front'] },
  {
    name: 'tests',
    reads: { of: [''] },
    share: { name: 'other tests', reads: { of: [''], not: ['front/'] } },
  },
  { name: 'lint', reads: { of: ['back/'] }, commands: [['lint', '--all']] },
  { name: 'always' },
]
const kept = path.join(root, 'made/passed.json')
const passes = (parts = PARTS, tools = 'v1') => new Passes(kept, { parts, tools, root })
/** What a run now leaves out, by name. */
const leftOut = (...of) => [
  ...passes(...of)
    .before()
    .keys(),
]
/** Keeps that `names` passed, or did not, in a run that left out what passed before. */
function ran(names, { passed = true, meanwhile = () => {} } = {}) {
  const one = passes()
  const before = one.before()
  meanwhile()
  one.keep(new Map(names.map((name) => [name, { passed }])), before)
}

test('what passed is left out as long as it reads and does the same, with the same tools', () => {
  write('front/window', 'one\n')
  write('back/source', 'one\n')
  write('made/front', 'built\n')
  assert.deepEqual(leftOut(), [])
  ran(['build', 'tests', 'lint', 'always'], { passed: false })
  assert.deepEqual(leftOut(), [], 'nothing passed')
  ran(['build', 'tests', 'lint', 'always'])
  assert.deepEqual(leftOut(), ['build', 'tests', 'lint'])
  assert.deepEqual(leftOut(PARTS, 'v2'), [], 'other tools')
  const others = PARTS.map((part) => ({ ...part, commands: [['another']] }))
  assert.deepEqual(leftOut(others), [], 'other commands')
})

test('a change leaves out what does not read it, and the share of a part that does not', () => {
  write('front/window', 'two\n')
  assert.deepEqual(leftOut(), ['other tests', 'lint'])
  // The rest of the tests passed: now they all have on these files.
  write('made/front', 'built again\n')
  ran(['build', 'tests'])
  assert.deepEqual(leftOut(), ['build', 'tests', 'lint'])
  write('back/source', 'two\n')
  assert.deepEqual(leftOut(), ['build'], 'the share reads this')
  ran(['tests', 'lint'], { meanwhile: () => write('back/source', 'three\n') })
  assert.deepEqual(leftOut(), ['build'], 'what changed as they ran, they may not have read')
})

test('a pass counts again once the files are as they were, but for what is made of them', () => {
  ran(['tests', 'lint'])
  write('front/window', 'one\n')
  write('back/source', 'one\n')
  // What the build made is of other files, whatever its time says.
  const later = new Date(Date.now() + 10_000)
  fs.utimesSync(path.join(root, 'made/front'), later, later)
  assert.deepEqual(leftOut(), ['tests', 'lint'])
  ran(['build'])
  assert.deepEqual(leftOut(), ['build', 'tests', 'lint'])
  fs.rmSync(path.join(root, 'made/front'))
  assert.deepEqual(leftOut(), ['tests', 'lint'], 'what it made is gone')
  // The last few, not every one.
  const at = (n) => write('back/source', `state ${n}\n`)
  for (let n = 0; n < 12; n++) {
    at(n)
    ran(['lint'])
  }
  const left = Array.from({ length: 12 }, (_, n) => (at(n), leftOut().includes('lint')))
  assert.deepEqual(left, [...Array(4).fill(false), ...Array(8).fill(true)])
})
