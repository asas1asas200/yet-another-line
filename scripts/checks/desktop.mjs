// Runs the tests of ya-line's suite for a desktop's own Bench, each in a new container of the
// desktop's image, side by side while the machine has room: what scripts/check-desktop-suites
// starts in the check container (docs/desktops.md).
//
//   node scripts/checks/desktop.mjs PROGRAM ENDING NAME... -- docker run OPTION... IMAGE
//
// PROGRAM is the suite, ENDING what the names of the desktop's tests end in, and each NAME a test
// file, or one test as FILE::TEST; every test with that ending without one.

import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'

import { endAll, run } from './command.mjs'
import { machineRoom, pool } from './pool.mjs'
import { duration, say, shown } from './say.mjs'
import * as tests from './tests.mjs'

/** How many containers run at once, each a whole desktop with Wine in it, and at least one. */
const MOST = 4

let interrupted
for (const name of ['SIGINT', 'SIGTERM', 'SIGHUP']) {
  process.on(name, () => {
    interrupted ??= name
    endAll()
  })
}
const split = process.argv.indexOf('--')
process.exit(await main(process.argv.slice(2, split), process.argv.slice(split + 1)))

async function main([program, ending, ...names], [docker, start, ...options]) {
  const suite = { crate: '', name: 'suite', program, cwd: 'crates/ya-line' }
  const all = (await tests.testsOf([suite])).filter(({ id }) => id.endsWith(ending))
  const has = ({ file, id }, name) => name === file || name === id
  const none = names.filter((name) => !all.some((test) => has(test, name)))
  if (none.length > 0) {
    console.error(`No test of ${none.join(', ')} ends in ${ending}`)
    return 2
  }
  const wanted = all.filter((test) => names.length === 0 || names.some((name) => has(test, name)))
  const jobs = Number(process.env.YA_LINE_CHECK_JOBS) || undefined
  const logs = path.join(process.env.CARGO_TARGET_DIR || 'target', 'check-logs', ending)
  const failed = []
  await pool(wanted, {
    least: jobs ?? 1,
    most: jobs ?? MOST,
    room: machineRoom(),
    stopped: () => interrupted !== undefined,
    start: async (test) => {
      const result = await inContainer(test, [docker, start], options, logs)
      if (interrupted) return
      const took = duration(result.seconds)
      if (!result.passed) failed.push(test.id)
      say(
        result.passed ? `passed  ${test.id}, ${took}` : `FAILED  ${test.id}, ${shown(result.log)}`,
      )
    },
  })
  if (interrupted) return 128 + os.constants.signals[interrupted]
  if (failed.length > 0) console.log(`Tests that failed: ${failed.sort().join(' ')}`)
  return failed.length > 0 ? 1 : 0
}

/** Runs `test` in a container of its own, which is removed when the test is ended at its limit. */
async function inContainer(test, command, options, logs) {
  const name = `ya-line-desktop-suites-${process.pid}-${test.id.replaceAll('::', '.')}`
  const log = path.join(logs, `${test.id.replaceAll('::', '/')}.log`)
  fs.rmSync(log, { force: true })
  const argv = [...command, '--name', name, ...options, ...tests.commandOf(test)]
  const result = await run(argv, { log, limit: tests.limitOf() })
  if (result.outran) await run([command[0], 'rm', '-f', name], { log, limit: 60 })
  if (!result.passed || tests.ranWhole(test, fs.readFileSync(log, 'utf8'))) return result
  return { ...result, passed: false }
}
