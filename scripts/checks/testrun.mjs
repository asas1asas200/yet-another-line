// Runs the tests a check takes, each a process of its own (docs/checks.md).

import { execFile } from 'node:child_process'
import fs from 'node:fs'
import path from 'node:path'
import { promisify } from 'node:util'

import { run } from './command.mjs'
import { Kept } from './kept.mjs'
import { STATIC_BUILD, staticBinary } from './parts.mjs'
import { machineRoom, pool } from './pool.mjs'
import { count, duration, placeOf, say, shown } from './say.mjs'
import * as tests from './tests.mjs'

/**
 * How much of a processor's time, in milliseconds, a test takes about, on real Wine and without,
 * and at most what it took by the clock: the next starts, once the least run, when the processors
 * can have worked that off.
 */
const WORK = { wine: 5000, quick: 1000 }
/**
 * How many tests run at once for each core, whatever room there is: beside sixteen on four cores,
 * tests failed that pass beside ten, and the rest was no sooner done.
 */
const MOST_PER_CORE = 2.5
/**
 * And how many at most, however many cores: the Benches of all of them share the X displays, of
 * which sway takes none above 32, and a test may have more than one Bench. Of the tests on real
 * Wine, beside forty on sixteen cores, a fifth failed, most of them for want of a display; beside
 * sixteen all passed, and were done sooner.
 */
const MOST = 16
/**
 * A test that starts no real Wine is to take no longer than this, in seconds, beside all else that
 * a check runs, where it takes about three times as long as alone; longer is said.
 */
const QUICK_LIMIT = 30
/** More failures than this in one run are no matter of load: none of them runs again alone. */
const MOST_AGAIN = 10

/**
 * How many tests run at once on a machine of so many `cores`: the `least`, whatever room it says it
 * has, and the `most`. The number a caller sets, `jobs`, is both.
 */
export function atOnce(cores, jobs) {
  return {
    least: jobs ?? Math.min(MOST, Math.max(4, cores)),
    most: jobs ?? Math.min(MOST, Math.ceil(cores * MOST_PER_CORE)),
  }
}

/**
 * Runs the tests a check takes, the longest first; one that fails keeps no other from running.
 * `check` says which: its `table` and `suite`, the tests `named`, those of them the caller `asked`
 * for, whether the `quick` ones run, the `whole`, whether the static build is made (`shipped`), and
 * whether one that failed runs `again`, alone. Resolves to a part's result, with every test's
 * (`results`), the slow quick ones (`slow`), those run again (`again`), those that made the prepared
 * Environment again (`remade`), what was left out for want of something (`skipped`) and what kept
 * fewer from running at once than the processors had time for (`held`); with whether only `some` of
 * what the quick check runs did, or `none`.
 */
export async function runTests(check) {
  const { table, target, env, messages, built, stopped, cores } = check
  const list = await tests.testsOf(tests.programsOf(fs.readFileSync(messages, 'utf8')))
  const { suite, suiteOnly } = check
  const amiss = tests.disagreements(table, { ...suite, tests: list, suiteOnly })
  if (amiss.length > 0) return { passed: false, said: amiss.join('\n') }

  const docker = check.shipped && (await dockerAnswers())
  const given = check.shipped
    ? ['static_binary', 'compatibility', ...(docker ? ['doctor_containers'] : [])]
    : []
  const wanted = tests.chosen(list, { ...check, given: new Set(given) })
  // A name that takes no test would pass without having shown anything: one the caller gave fails,
  // and those the changes select are named as left out.
  const idle = check.named.filter(
    (name) => !wanted.some((test) => [test.file, test.id].includes(name)),
  )
  if (idle.length > 0 && check.asked.length > 0) {
    const why = 'there is none, or it needs the static build (--static), Docker or a desktop image'
    return {
      passed: false,
      none: true,
      said: `no test runs by the name ${idle.join(', ')}: ${why}`,
    }
  }

  const times = new Kept(path.join(target, 'check-times.json'))
  const last = ({ id }) => times.entries[id] ?? Infinity
  wanted.sort((a, b) => last(b) - last(a))
  const makers = new Map()
  const wantedJobs = wanted.map(jobOf)
  const jobs = [...makers.values(), ...wantedJobs]
  const files = new Map()
  for (const { test } of jobs)
    files.set(test.file, { left: (files.get(test.file)?.left ?? 0) + 1, results: [] })
  say(
    `${count(jobs.length, 'test process', 'test processes')}, of ${count(files.size, 'test file')}`,
  )

  const held = new Set()
  await pool(jobs, {
    ...atOnce(cores, check.jobs),
    takes: ({ test }) => (!check.jobs && tests.onWine(table, test) ? 2 : 1),
    apart: ({ test }) => {
      const work = tests.onWine(table, test) ? WORK.wine : WORK.quick
      return Math.min(work, last(test) * 1000) / cores
    },
    room: machineRoom({
      lacks: (what) => {
        if (!held.has(what)) say(`fewer tests run at once for now, as ${what}`)
        held.add(what)
      },
    }),
    stopped,
    start: async (job) => {
      const result = await job.run()
      job.ended = true
      if (stopped()) return
      const file = files.get(job.test.file)
      file.results.push({ ...result, job, id: job.test.id })
      file.left -= 1
      if (!result.passed) say(`FAILED  ${job.test.id}, ${howFailed(result)}`)
      if (file.left === 0) fileEnded(job.test.file, file.results)
    },
  })

  const results = [...files.values()].flatMap((file) => file.results)
  const passed = results.filter((result) => result.passed)
  times.write(Object.fromEntries(passed.map(({ id, seconds }) => [id, Number(seconds.toFixed(2))])))
  if (stopped() || results.some((result) => result.outran)) await endLeftBenches()
  const failed = results.filter((result) => !result.passed)
  const again = check.again && !stopped() ? await runAgain(failed) : []
  const broken = failed.filter(({ id }) => !again.some((one) => one.id === id && one.passed))
  const names = broken.map(({ id }) => id).sort()
  return {
    passed: broken.length === 0 && !stopped(),
    said: broken.length > 0 ? `Tests that failed: ${names.join(' ')}` : undefined,
    results,
    again,
    slow: passed
      .filter(({ job, seconds }) => seconds > QUICK_LIMIT && !tests.onWine(table, job.test))
      .map(({ id, seconds }) => `${id} took ${duration(seconds)}`),
    remade: check.whole ? tests.madeAgain(env.YA_LINE_TEST_ENVIRONMENTS) : [],
    held: [...held],
    skipped: [
      ...(check.whole && !docker ? ['the container tests, as Docker does not answer'] : []),
      ...(idle.length > 0 ? [`${idle.join(', ')}, whose tests need more than this run has`] : []),
    ],
    some: !check.quick && !check.whole,
  }

  /** What runs `test`, and once it can. */
  function jobOf(test) {
    // What names the static build for a test of it, which runs once that is built.
    let variable
    if (test.ignored) variable = 'YA_LINE_STATIC_BINARY'
    else if (check.shipped && table.get(test.file)?.build === 'static')
      variable = 'YA_LINE_TEST_BINARY'
    const maker = tests.onWine(table, test) ? makerFor(test, variable) : undefined
    return job(test, variable, () => maker?.ended ?? true)
  }

  /**
   * The job that makes what `test`, one on real Wine, may start from: one for each build and Bench
   * kind, before any of those tests. Left to make it themselves, the first would, and the others
   * wait for it, idle, and then all begin at once.
   */
  function makerFor(test, variable) {
    const wantedMaker = tests.makerOf(test)
    if (!wantedMaker) return undefined
    const id = `${wantedMaker}${variable ? ', the static build' : ''}`
    if (!makers.has(id)) {
      const maker = list.find((one) => one.id === wantedMaker)
      if (!maker) throw new Error(`no test ${wantedMaker} in crates/ya-line/tests/`)
      makers.set(id, job({ ...maker, id }, variable))
    }
    return makers.get(id)
  }

  function job(test, variable, ready = () => true) {
    return {
      test,
      ready: () => (!variable || built() !== undefined) && ready(),
      run: async () => {
        if (variable && !built().passed) return { passed: false, seconds: 0, waited: STATIC_BUILD }
        const more = variable ? { [variable]: staticBinary(target) } : {}
        return runTest(test, { ...env, ...more }, times.entries[test.id])
      },
    }
  }

  async function runTest(test, env, last) {
    const log = path.join(check.logs, `${test.id.replaceAll('::', '/')}.log`)
    fs.rmSync(log, { force: true })
    const limit = tests.limitOf(last)
    const result = await run(tests.commandOf(test), { cwd: test.cwd, env, log, limit })
    if (!result.passed || tests.ranWhole(test, fs.readFileSync(log, 'utf8'))) return result
    fs.appendFileSync(log, '\nThe process ended well, but did not run every test it was to.\n')
    return { ...result, passed: false }
  }

  /**
   * Runs each of the `failed` tests once more, alone: one that passes then failed for the load of
   * the others beside it, which is said, with both its logs, and never passed over.
   */
  async function runAgain(failed) {
    const ran = failed.filter((result) => !result.waited)
    if (ran.length > MOST_AGAIN) return []
    const again = []
    for (const { id, job, log, outran } of ran) {
      if (stopped()) break
      const loaded = log.replace(/\.log$/, '.under-load.log')
      fs.renameSync(log, loaded)
      say(`runs again, alone: ${id}`)
      const { passed, seconds } = await job.run()
      if (stopped()) break
      const under = outran ? 'ended at its time limit' : 'failed'
      const said =
        `${id} ${under} under load, ${passed ? 'passed' : 'failed'} alone, in ${duration(seconds)}; ` +
        `its log under load ${placeOf(loaded)}, alone ${placeOf(log)}`
      again.push({ id, passed, said })
    }
    return again
  }

  /** Ends the Benches that tests ended by force left running, as the next Bench would. */
  async function endLeftBenches() {
    const bench = path.join(target, 'debug/ya-line-bench')
    if (!fs.existsSync(bench)) return
    await run([bench, 'clean'], { env, log: path.join(check.logs, 'left-benches.log'), limit: 60 })
  }
}

function howFailed({ waited, seconds, log }) {
  return waited ? `not run, as the ${waited} failed` : `after ${duration(seconds)}; ${shown(log)}`
}

/** Tells of one test file as its last test ended. */
function fileEnded(file, results) {
  const failed = results.filter((result) => !result.passed).length
  const longest = Math.max(...results.map((result) => result.seconds))
  const many = results.reduce((sum, { job }) => sum + job.test.count, 0)
  const what = `${file}, ${count(many, 'test')}, the longest ${duration(longest)}`
  say(failed > 0 ? `FAILED  ${what}: ${failed} failed` : `passed  ${what}`)
}

async function dockerAnswers() {
  try {
    await promisify(execFile)('docker', ['info'], { timeout: 20_000 })
    return true
  } catch {
    return false
  }
}
