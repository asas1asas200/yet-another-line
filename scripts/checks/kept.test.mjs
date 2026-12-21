import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { after, test } from 'node:test'

import { Checkout, Kept, isRead } from './kept.mjs'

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
