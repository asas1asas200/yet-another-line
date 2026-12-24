import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { after, beforeEach, test } from 'node:test'

const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'check-desktop-'))
after(() => fs.rmSync(dir, { recursive: true }))
const logs = path.join(dir, 'check-logs/_in_a_test_bench')
const TESTS = ['cli::help', 'tray::docks_in_a_test_bench', 'focus::stays_in_a_test_bench']
const [, TRAY, FOCUS] = TESTS

/** A suite of the shape ya-line's has: a test fails as often as a file named after it says. */
const program = script(
  'suite.sh',
  `case " $* " in
*" --list "*) printf '%s: test\\n' ${TESTS.join(' ')} ;;
*)
  left=$(cat "${dir}/$2" 2>/dev/null || echo 0)
  if [ "$left" -gt 0 ]; then
    echo $((left - 1)) >"${dir}/$2"
    echo "test result: FAILED. 0 passed; 1 failed; 0 ignored;"
    exit 101
  fi
  echo "test result: ok. 1 passed; 0 failed; 0 ignored;"
  ;;
esac`,
)
/** Docker: names each container it is asked for, and runs in it what stands after the image. */
const docker = script(
  'docker.sh',
  `echo "$3" >>"${dir}/containers"
while [ "$1" != image ]; do shift; done
shift
exec "$@"`,
)

function script(name, text) {
  const file = path.join(dir, name)
  fs.writeFileSync(file, `#!/bin/sh\n${text}\n`)
  fs.chmodSync(file, 0o755)
  return file
}

/** Runs the tests of the Bench, those `failing` names as often as it says, with `options`. */
function ran(failing, ...options) {
  for (const [name, times] of Object.entries(failing)) fs.writeFileSync(path.join(dir, name), times)
  const argv = [...options, program, '_in_a_test_bench', '--', docker, 'run', 'image']
  const env = { ...process.env, CARGO_TARGET_DIR: dir, YA_LINE_CHECK_JOBS: '2' }
  // It takes the suite as one in ya-line's own folder, where the check runs from.
  const run = spawnSync('node', ['scripts/checks/desktop.mjs', ...argv], { env, encoding: 'utf8' })
  const containers = fs.readFileSync(path.join(dir, 'containers'), 'utf8').trim().split('\n')
  return { status: run.status, said: run.stdout, containers }
}

beforeEach(() => {
  for (const name of [...TESTS, 'containers']) fs.rmSync(path.join(dir, name), { force: true })
})

test('the tests of the Bench run, each in a container of its own, and one that fails is named', () => {
  const { status, said, containers } = ran({ [TRAY]: '1' })
  assert.equal(status, 1)
  assert.match(said, new RegExp(`passed  ${FOCUS}, .*`))
  assert.match(said, new RegExp(`^Tests that failed: ${TRAY}$`, 'm'))
  assert.equal(new Set(containers).size, 2)
  assert.doesNotMatch(said, /Ran again|cli::help/)
})

test('one that fails runs once more alone when asked for, and is told of when it passes', () => {
  const { status, said, containers } = ran({ [TRAY]: '1' }, '--again')
  assert.equal(status, 0, said)
  assert.match(said, new RegExp(`^Ran again: ${TRAY} failed under load, passed alone, in `, 'm'))
  assert.doesNotMatch(said, /Tests that failed/)
  assert.equal(new Set(containers).size, 3, 'a container of its own again')
  const text = (name) => fs.readFileSync(path.join(logs, 'tray', name), 'utf8')
  assert.match(text('docks_in_a_test_bench.under-load.log'), /FAILED/)
  assert.match(text('docks_in_a_test_bench.log'), /test result: ok/)
})

test('one that fails alone too is a failure', () => {
  const { status, said } = ran({ [TRAY]: '2', [FOCUS]: '1' }, '--again')
  assert.equal(status, 1)
  assert.match(said, new RegExp(`^Ran again: ${TRAY} failed under load, failed alone, in `, 'm'))
  assert.match(said, new RegExp(`^Ran again: ${FOCUS} failed under load, passed alone, in `, 'm'))
  assert.match(said, new RegExp(`^Tests that failed: ${TRAY}$`, 'm'))
})
