import assert from 'node:assert/strict'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { after, test } from 'node:test'

import { atOnce, runTests } from './testrun.mjs'
import { readTable } from './tests.mjs'

const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'check-testrun-'))
after(() => fs.rmSync(dir, { recursive: true }))

const NAMES = ['cli::help', 'cli::version', 'focus::on_gnome']
const table = readTable('cli quick development\nfocus wine development\n')
const suite = { files: ['cli', 'focus'], suite: 'mod cli;\nmod focus;\n' }

/**
 * A test program of the shape ya-line's has, whose tests pass, but for those a file named after
 * them says how often to fail; those of `focus` are ignored, as they need a desktop.
 */
function build() {
  const program = path.join(dir, 'suite.sh')
  const list = (names) => names.map((name) => `echo '${name}: test'`).join('; ')
  const ignored = NAMES.filter((name) => name.startsWith('focus::'))
  fs.writeFileSync(
    program,
    `#!/bin/sh
case " $* " in
*" --list "*" --ignored "*) ${list(ignored)} ;;
*" --list "*) ${list(NAMES)} ;;
*)
  left=$(cat "${dir}/$2" 2>/dev/null || echo 0)
  if [ "$left" -gt 0 ]; then
    echo $((left - 1)) >"${dir}/$2"
    echo "test result: FAILED. 0 passed; 1 failed; 0 ignored;"
    exit 101
  fi
  echo "test result: ok. 1 passed; 0 failed; 0 ignored;"
  ;;
esac
`,
  )
  fs.chmodSync(program, 0o755)
  const manifest = path.join(dir, 'Cargo.toml')
  fs.writeFileSync(manifest, '[package]\nname = "ya-line"\n')
  const messages = path.join(dir, 'messages.json')
  const artifact = {
    ...{ reason: 'compiler-artifact', manifest_path: manifest, executable: program },
    ...{ target: { name: 'suite', kind: ['test'] }, profile: { test: true } },
  }
  fs.writeFileSync(messages, `${JSON.stringify(artifact)}\n`)
  return messages
}
const messages = build()

/** The result of a run of these tests, two at once. */
const ran = (options) =>
  runTests({
    ...{ table, suite, named: [], asked: [], quick: false, whole: false, passed: () => false },
    ...{ target: dir, logs: path.join(dir, 'logs'), messages, env: process.env },
    ...{ cores: 1, jobs: 2, stopped: () => false, built: () => undefined },
    ...options,
  })
const ids = ({ results }) => results.map(({ id }) => id).sort()

test('as many run at once as the cores work off, and no more than have displays', () => {
  assert.deepEqual(atOnce(2), { least: 4, most: 5 })
  assert.deepEqual(atOnce(4), { least: 4, most: 10 })
  for (const cores of [16, 64]) assert.deepEqual(atOnce(cores), { least: 16, most: 16 })
  assert.deepEqual(atOnce(16, 40), { least: 40, most: 40 }, 'a caller knows better')
})

test('a run says which of the tests ran, and whether they were all', async () => {
  const quick = await ran({ quick: true })
  assert.deepEqual(ids(quick), ['cli::help', 'cli::version'])
  assert.ok(quick.passed && !quick.some && quick.skipped.length === 0)
  const one = await ran({ named: ['cli::help'], asked: ['cli::help'] })
  assert.deepEqual(ids(one), ['cli::help'])
  assert.ok(one.passed && one.some)
})

test('a name that runs no test fails when it was asked for, and is told when changes select it', async () => {
  for (const name of ['focus', 'focus::on_gnome', 'cli::no_such']) {
    const { passed, none, said } = await ran({ named: ['cli', name], asked: ['cli', name] })
    assert.ok(!passed && none, name)
    assert.match(said, new RegExp(`^no test runs by the name ${name}: `))
  }
  const changed = await ran({ quick: true, named: ['cli', 'focus'] })
  assert.ok(changed.passed)
  assert.deepEqual(changed.skipped, ['focus, whose tests need more than this run has'])
})

test('a test that fails is named; run again alone it may pass, which is told', async () => {
  const fails = (often) => fs.writeFileSync(path.join(dir, 'cli::help'), `${often}\n`)
  fails(1)
  const once = await ran({ quick: true })
  assert.ok(!once.passed)
  assert.equal(once.said, 'Tests that failed: cli::help')
  assert.deepEqual(ids(once), ['cli::help', 'cli::version'], 'it kept no other from running')
  fails(1)
  const again = await ran({ quick: true, again: true })
  assert.ok(again.passed)
  const [{ id, said }] = again.again
  assert.equal(id, 'cli::help')
  assert.match(
    said,
    /^cli::help failed under load, passed alone, in .* its log under load .*under-load\.log, alone /,
  )
  fails(2)
  const twice = await ran({ quick: true, again: true })
  assert.ok(!twice.passed)
  assert.equal(twice.said, 'Tests that failed: cli::help')
})
