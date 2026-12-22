// The local check, which scripts/check starts (docs/checks.md): runs the parts side by side, the
// tests among them, and says what failed, how long each took, and what it left out as passed
// before.

import { execFileSync, spawnSync } from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { parseArgs } from 'node:util'

import { endAll, run } from './command.mjs'
import { runParts, taken } from './graph.mjs'
import { Passes } from './kept.mjs'
import { OTHER_TESTS, STATIC_BUILD, TESTS, partsOf } from './parts.mjs'
import { count, duration, say, shown } from './say.mjs'
import { runTests } from './testrun.mjs'
import * as tests from './tests.mjs'

const USAGE = `usage: scripts/check [--plan] [--fresh] [--again] [--whole | --changed [BASE]]
       scripts/check [--plan] [--again] [--static] --test NAME...`
/** How long a part may take, in seconds, so that one that waits for what never comes ends. */
const PART_LIMIT = 1800

const cores = os.availableParallelism()
const target = path.resolve(process.env.CARGO_TARGET_DIR || 'target')
const logs = path.join(target, 'check-logs')
let interrupted

for (const name of ['SIGINT', 'SIGTERM', 'SIGHUP']) {
  process.on(name, () => {
    interrupted ??= name
    endAll()
  })
}
process.exit(await main(readArguments(process.argv.slice(2))))

async function main(asked) {
  const table = tests.readTable(fs.readFileSync('scripts/check-tests', 'utf8'))
  const suite = tests.suiteOf('crates/ya-line/tests')
  const amiss = tests.disagreements(table, suite)
  if (amiss.length > 0) refuse(amiss.join('\n'))

  const only = asked.mode === 'test'
  const whole = asked.mode === 'whole'
  // The tests that run by name besides those of the mode: whole files, or one test each.
  const named = asked.mode === 'changed' ? selected(asked.base, table) : asked.names
  const files = named.map((name) => name.split('::')[0])
  const suiteOnly = only && files.every((file) => !file.includes('/'))
  const unknown = files.filter((file) => !file.includes('/') && !table.has(file))
  if (unknown.length > 0) refuse(`no test file of ya-line: ${unknown.join(', ')}`)
  if (!asked.plan) begin()

  const messages = path.join(logs, 'test-programs.json')
  const wine = whole || named.some((name) => tests.namesWine(table, name))
  const all = partsOf({ target, messages, suiteOnly, shipped: asked.shipped, wine, whole })
  const passes = new Passes(path.join(target, 'check-passed.json'), {
    // What the quick check would run: the whole check runs each part of it, some with more, so that
    // what passes there need not run again here.
    parts: partsOf({ target, messages }),
    tools: `${process.version} ${execFileSync('rustc', ['-vV'], { encoding: 'utf8' })}`,
  })
  const before = asked.fresh ? new Map() : passes.before()
  const wanted = (name) => !only || name === TESTS || name === STATIC_BUILD
  // What is asked for by name runs whatever passed before.
  const done = (name) => before.has(name) && !(name === TESTS && named.length > 0)
  if (only) {
    // Beside the tests themselves, only what they need is of this run: the built frontend, if any.
    const needs = taken(all, { wanted, done: () => false }).map((part) => part.name)
    for (const name of before.keys())
      if (name === TESTS || !needs.includes(name)) before.delete(name)
  }
  const parts = taken(all, { wanted, done })
  const quick = !only && !whole && !before.has(TESTS)
  // Whether a test file's quick tests are left out, as they passed on the same files.
  const naming = before.has(OTHER_TESTS) ? tests.namingFrontend() : []
  const passed = (file) => before.has(OTHER_TESTS) && !tests.readsFrontend(naming, file)
  if (asked.plan) return plan(asked, { parts, before, table, named, quick, passed })

  fs.mkdirSync(logs, { recursive: true })
  for (const [name, at] of before) say(`left out, as it passed on the same files at ${at}: ${name}`)
  const env = environment(whole)
  const results = new Map()
  const stopped = () => interrupted !== undefined
  const check = {
    ...{ table, suite, suiteOnly, named, asked: asked.names, quick, whole, passed },
    ...{ shipped: asked.shipped, again: asked.again },
    ...{ target, logs, messages, env, cores, jobs: asked.jobs, stopped },
    built: () => results.get(STATIC_BUILD),
  }
  const own = [env.YA_LINE_TEST_SHARED, ...(whole ? [env.YA_LINE_TEST_ENVIRONMENTS] : [])]
  const emptied = () => {
    for (const folder of own) fs.rmSync(folder, { recursive: true, force: true })
  }
  emptied()
  await runParts(
    parts.map((part) => ({
      ...part,
      run: () => {
        passes.begins(part.name)
        return runPart(part, env, check)
      },
    })),
    {
      most: Math.max(3, cores),
      stopped,
      told: (part, result) => {
        results.set(part.name, result)
        if (!interrupted) told(part.name, result)
      },
    },
  )
  emptied()
  passes.keep(results, before)
  return finish(asked, { parts, before, results })
}

/**
 * Makes ready for a run that does more than plan. Two checks of one checkout at a time would write
 * the same files, the built frontend and the test programs' list among them, and the tests of
 * each would wait on the other's: the second is refused, wherever Cargo builds. The lock goes as
 * this process does, however it ends.
 */
function begin() {
  if (process.getuid() === 0) {
    refuse(
      'The tests need a user whom file modes bind, as some take a permission away from ya-line:\n' +
        'run scripts/check as another user than root (docs/agents/cloud-session.md)',
    )
  }
  fs.mkdirSync('target', { recursive: true })
  const lock = fs.openSync('target/check.lock', 'a')
  const { status, error } = spawnSync('flock', ['--nonblock', '3'], {
    stdio: ['ignore', 'inherit', 'inherit', lock],
  })
  if (status === 1) refuse('scripts/check: another check runs in this checkout: wait for its end')
  if (status !== 0) throw error ?? new Error(`flock ended with ${status}`)
}

/** What the caller asks for. */
function readArguments(args) {
  const flags = ['plan', 'fresh', 'again', 'whole', 'test', 'static', 'changed']
  const options = Object.fromEntries(
    flags.map((name) => [name, { type: 'boolean', default: false }]),
  )
  let read
  try {
    read = parseArgs({ args, options, allowPositionals: true })
  } catch (error) {
    refuse(`${error.message}\n${USAGE}`)
  }
  const { values, positionals: names } = read
  const modes = ['whole', 'test', 'changed'].filter((name) => values[name])
  const mode = modes[0] ?? 'quick'
  const [least, most] = { quick: [0, 0], whole: [0, 0], changed: [0, 1], test: [1, Infinity] }[mode]
  const right = modes.length < 2 && names.length >= least && names.length <= most
  if (!right || (values.static && mode !== 'test')) refuse(USAGE)
  const jobs = process.env.YA_LINE_CHECK_JOBS
  if (jobs && !/^[1-9][0-9]*$/.test(jobs)) {
    refuse(`scripts/check: YA_LINE_CHECK_JOBS is "${jobs}", not a positive whole number`)
  }
  return {
    mode,
    plan: values.plan,
    fresh: values.fresh || mode === 'whole',
    again: values.again,
    shipped: values.static || mode === 'whole',
    names: mode === 'test' ? names : [],
    base: mode === 'changed' ? (names[0] ?? upstream()) : undefined,
    jobs: jobs ? Number(jobs) : undefined,
  }
}

function upstream() {
  try {
    return git('rev-parse', '--abbrev-ref', '--symbolic-full-name', '@{upstream}')
  } catch {
    return refuse('scripts/check --changed: name the base, as the branch has no upstream')
  }
}

/** The test files the changes since `base`, committed or not, can affect, by scripts/check-map. */
function selected(base, table) {
  const changed = [
    git('diff', '--no-renames', '--name-only', git('merge-base', 'HEAD', base)),
    git('ls-files', '--others', '--exclude-standard'),
  ]
  const names = execFileSync('scripts/check-select', {
    input: `${changed.join('\n')}\n`,
    encoding: 'utf8',
  })
    .split('\n')
    .filter(Boolean)
  const files = names.includes('ALL')
    ? [...table.keys()].filter((name) => !name.includes('/'))
    : names
  say(`the changes since ${base} select: ${files.join(' ') || 'no test on real Wine'}`)
  return files
}

/**
 * The environment every part and test runs in. The builds the check tests are the ones it makes: a
 * development build, which fetches from addresses only a Bench's local server answers, and the
 * static one, given no address (docs/compatibility.md). What the caller has set for a build of
 * another kind, as crates/ya-line/build.rs reads it, and a binary the caller names, are not theirs.
 * The whole check makes its own prepared Environments (docs/checks.md), in a store it empties first
 * and removes as it ends, so that it never uses one an earlier run made; the other modes use the
 * store `cargo test` does, which persists. What the tests' copies of those share is copied once
 * beside the Benches, for this run, where no link leads there from the store, as in the check
 * container.
 */
function environment(whole) {
  const env = { ...process.env, CARGO_TARGET_DIR: target }
  const others = ['BUILD_ID', 'COMPATIBILITY_URL', 'RELEASES_URL', 'DEFAULT_PROFILE']
  for (const name of [...others, 'TEST_BINARY', 'STATIC_BINARY']) delete env[`YA_LINE_${name}`]
  if (whole) env.YA_LINE_TEST_ENVIRONMENTS = path.join(target, 'test-environments-check')
  env.YA_LINE_TEST_SHARED = path.join(os.tmpdir(), `check-shared-${process.pid}`)
  return env
}

/** Runs one part: its function, or its commands one after another, up to one that fails. */
async function runPart({ name, commands = [], does, env: more, nice, out }, env, check) {
  const began = performance.now()
  const log = path.join(logs, `${name.replaceAll(/[^A-Za-z0-9]+/g, '-')}.log`)
  for (const file of [log, out]) if (file) fs.rmSync(file, { force: true })
  const command = (argv) =>
    run(argv, { env: { ...env, ...more }, log, out, limit: PART_LIMIT, nice })
  let result = { passed: true }
  if (name === TESTS) result = await runTests(check)
  else if (does) result = await does(command)
  for (const argv of commands) if (result.passed) result = await command(argv)
  // What an interrupt ended has not failed.
  if (interrupted && !result.passed) result = { ...result, waited: 'an interrupt' }
  return { log, ...result, seconds: (performance.now() - began) / 1000 }
}

/** Prints what a run would do; nothing is run. */
function plan(asked, { parts, before, table, named, quick, passed }) {
  const lines = [`${title(asked)} would run:`]
  for (const { name, after } of parts) {
    lines.push(`  ${name}${after.length > 0 ? `, after: ${after.join(', ')}` : ''}`)
  }
  for (const [name, at] of before)
    lines.push(`and leave out, as it passed on the same files at ${at}: ${name}`)
  if (parts.some((part) => part.name === TESTS)) lines.push('The tests, each a process of its own:')
  for (const [name, { kind, build, wine }] of table) {
    const one = `${name}::`
    const single = named
      .filter((test) => test.startsWith(one))
      .map((test) => test.slice(one.length))
    const all = asked.mode === 'whole' || named.includes(name)
    const most = !all && quick && kind === 'quick' && !passed(name)
    if (!all && !most && single.length === 0) continue
    const left = most ? [...wine].filter((test) => !single.includes(test)) : []
    let line = `  ${name}`
    if (asked.shipped && build === 'static') line += ', against the static binary'
    if (left.length > 0) line += `, leaving out: ${left.join(', ')}`
    if (!all && !most) line += `: ${single.join(', ')}`
    lines.push(line)
  }
  if (quick || asked.mode === 'whole')
    lines.push("  the crates' unit tests, and their other test programs")
  console.log(lines.join('\n'))
  return 0
}

/** Tells of one part as it ended. */
function told(name, { passed, waited, seconds, said, log }) {
  if (waited) say(`not run: ${name}, as ${waited} failed`)
  else if (passed) say(`passed  ${name}, ${duration(seconds)}`)
  else say(`FAILED  ${name}, after ${duration(seconds)}${said ? `:\n${said}` : `; ${shown(log)}`}`)
}

/** Says how long everything took and how the run went, and gives its exit status. */
function finish(asked, { parts, before, results }) {
  if (interrupted) {
    say(`ended by ${interrupted}`)
    return 128 + os.constants.signals[interrupted]
  }
  const suite = results.get(TESTS) ?? {}
  const {
    results: ran = [],
    again = [],
    slow = [],
    remade = [],
    skipped = [],
    held = [],
    said,
  } = suite
  const line = (name, seconds) => console.log(`${duration(seconds).padStart(10)}  ${name}`)
  const longest = (all) => all.sort((a, b) => b[1] - a[1])
  console.log('\nHow long each part took, side by side:')
  const took = [...results].filter(([, { seconds }]) => seconds >= 0.05)
  for (const [name, seconds] of longest(took.map(([name, result]) => [name, result.seconds])))
    line(name, seconds)
  if (ran.length > 0) {
    const all = ran.reduce((sum, { seconds }) => sum + seconds, 0)
    console.log(
      `The longest of ${count(ran.length, 'test process', 'test processes')}, which took ${duration(all)} added up:`,
    )
    for (const [id, seconds] of longest(ran.map(({ id, seconds }) => [id, seconds])).slice(0, 5))
      line(id, seconds)
  }
  console.log(`In all: ${duration(performance.now() / 1000)}`)
  if (held.length > 0) {
    console.log(
      `\nWarning: for a while fewer tests ran at once than the processors had time for, as ${held.join(', and ')}.`,
    )
  }
  if (slow.length > 0) {
    console.log(
      `\nWarning: tests that start no real Wine and yet took long:\n  ${slow.join('\n  ')}`,
    )
  }
  if (remade.length > 0) {
    console.log(
      '\nWarning: tests that made the prepared Environment again, in place of the one others use:\n' +
        `  ${remade.join('\n  ')}`,
    )
  }
  if (again.length > 0) {
    console.log('\nFailed beside others, and run again alone:')
    for (const one of again) console.log(`Ran again: ${one.said}`)
  }
  const broken = parts.map((part) => part.name).filter((name) => !results.get(name).passed)
  if (broken.length > 0) {
    console.log(`\n${said ? `${said}\n` : ''}FAILED: ${broken.join(', ')}`)
    return 1
  }
  if (before.size > 0) {
    console.log(
      `\nLeft out, as they passed on the same files before: ${[...before.keys()].join(', ')}.`,
    )
  }
  const passed = {
    whole: 'All checks passed',
    quick: 'The quick check passed: every part that starts no real Wine',
    test: `The tests ${asked.names.join(' ')} passed`,
    changed: `The quick check and the tests the changes since ${asked.base} select passed`,
  }[asked.mode]
  const but = [
    ...(skipped.length > 0 ? [`except ${skipped.join(' and ')}`] : []),
    ...(again.length > 0 ? ['with a warning: tests that failed beside others passed alone'] : []),
  ]
  console.log(`\n${[passed, ...but].join(', ')}.`)
  if (asked.mode === 'changed') console.log('The whole check runs the other tests too.')
  return 0
}

function title({ mode, names, base, shipped }) {
  if (mode === 'quick') return 'scripts/check, the quick check,'
  if (mode === 'test') return `scripts/check${shipped ? ' --static' : ''} --test ${names.join(' ')}`
  return `scripts/check --${mode}${mode === 'changed' ? ` ${base}` : ''}`
}

function git(...args) {
  return execFileSync('git', args, {
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'inherit'],
  }).trim()
}

/** Refuses the call before any work, as a usage error does. */
function refuse(why) {
  console.error(why)
  process.exit(2)
}
