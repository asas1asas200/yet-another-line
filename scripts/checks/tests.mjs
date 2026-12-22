// The tests of the check: which there are, which a run takes, and how each is run, a process of its
// own (docs/checks.md).

import { execFile, spawnSync } from 'node:child_process'
import fs from 'node:fs'
import path from 'node:path'
import { promisify } from 'node:util'

import { duration } from './say.mjs'

const exec = promisify(execFile)

/** ya-line's test program, whose modules are the files of `crates/ya-line/tests/`. */
const SUITE = 'suite'
/**
 * How long a test may take, in seconds, before it is ended: this at least, and this when it never
 * ran here. Both are far beyond any test, so that load ends none.
 */
const LEAST_LIMIT = 300
const UNKNOWN_LIMIT = 600
/** How long a test program has to name its tests, in milliseconds, which it does at once. */
const LIST_LIMIT = 60_000

/**
 * Reads the table of test files, `scripts/check-tests`: each name with its `kind`, `quick` or
 * `wine`; its `build`, `static` or `development`; and in `wine` the tests of a quick file that
 * start real Wine.
 */
export function readTable(text) {
  const table = new Map()
  let last
  for (const [at, line] of text.split('\n').entries()) {
    const words = line.replace(/#.*/, '').trim().split(/\s+/).filter(Boolean)
    if (words.length === 0) continue
    const refuse = (why) => {
      throw new Error(`scripts/check-tests, line ${at + 1}: ${why}: ${line.trim()}`)
    }
    if (/^\s/.test(line)) {
      if (last?.kind !== 'quick') refuse('only a quick file leaves tests out')
      if (words.length !== 1) refuse('one test a line')
      last.wine.add(words[0])
      continue
    }
    const [name, kind, build, ...more] = words
    if (
      !['quick', 'wine'].includes(kind) ||
      !['static', 'development'].includes(build) ||
      more.length
    ) {
      refuse('not NAME, quick or wine, static or development')
    }
    if (table.has(name)) refuse('the second line of that name')
    last = { kind, build, wine: new Set() }
    table.set(name, last)
  }
  return table
}

/** The test files of ya-line in `dir`, by name, and the text of the program they are modules of. */
export function suiteOf(dir) {
  const names = fs.readdirSync(dir).filter((name) => name.endsWith('.rs') && name !== `${SUITE}.rs`)
  return {
    files: names.map((name) => path.basename(name, '.rs')).sort(),
    suite: fs.readFileSync(path.join(dir, `${SUITE}.rs`), 'utf8'),
  }
}

/**
 * What the table and the files disagree on, a line each: a file of `crates/ya-line/tests/` that
 * the table or the suite does not name would run in no check, with nothing said, and a name the
 * table leaves out of the quick check that no test has would leave out nothing. The names of tests
 * are known only once the programs are built: until then, `tests` is not given. With `suiteOnly`,
 * only ya-line's own test program is, and none of another crate's.
 */
export function disagreements(table, { files, suite, tests, suiteOnly = false }) {
  const said = []
  const modules = new Set([...suite.matchAll(/^mod ([a-z0-9_]+);$/gm)].map((found) => found[1]))
  for (const file of files) {
    if (!modules.has(file)) said.push(`tests/${file}.rs is no module of tests/${SUITE}.rs`)
    if (!table.has(file)) {
      said.push(`tests/${file}.rs is not in scripts/check-tests: say whether it starts real Wine`)
    }
  }
  const names = new Set(tests?.map((test) => test.id))
  const others = new Set(tests?.map((test) => test.file))
  for (const [name, { wine }] of table) {
    const there = name.includes('/')
      ? !tests || suiteOnly || others.has(name)
      : files.includes(name)
    if (!there) said.push(`scripts/check-tests names ${name}, which is no test file`)
    for (const test of wine) {
      if (tests && !names.has(`${name}::${test}`)) {
        said.push(`scripts/check-tests names ${test}, which is no test of tests/${name}.rs`)
      }
    }
  }
  return said
}

/**
 * The test programs of a build, from Cargo's messages (`--message-format json`), one a line: each
 * crate's unit tests (`unit`) and each of its test programs, with the crate's folder (`cwd`), where
 * Cargo would run it.
 */
export function programsOf(messages) {
  return messages
    .split('\n')
    .filter((line) => line.startsWith('{'))
    .map((line) => JSON.parse(line))
    .filter(
      ({ reason, profile, executable }) =>
        reason === 'compiler-artifact' && profile.test && executable,
    )
    .map(({ target, executable, manifest_path: manifest }) => ({
      crate: /^name = "(?:ya-line-)?(.*)"$/m.exec(fs.readFileSync(manifest, 'utf8'))[1],
      name: target.name,
      unit: target.kind.includes('test') ? undefined : target.kind.includes('bin') ? 'bin' : 'lib',
      program: executable,
      cwd: path.dirname(manifest),
    }))
}

/**
 * The tests of `programs`: each with its `file`, `FILE` for ya-line's own and `CRATE/PROGRAM` for
 * another crate's; its `id`, `FILE::TEST`, by which `--test` names it; the name its program has for
 * it (`test`); and whether it is `ignored`. A crate's unit tests are one entry of `count` tests,
 * run as one process.
 */
export async function testsOf(programs) {
  const lists = await Promise.all(
    programs.map(async (program) => {
      const [all, ignored] = await Promise.all([names(program), names(program, '--ignored')])
      if (program.unit) {
        const file = `${program.crate}/${program.unit}`
        return all.length > 0
          ? [{ ...program, file, id: `${file}, unit tests`, count: all.length }]
          : []
      }
      const skipped = new Set(ignored)
      return all.map((test) => {
        const own = program.name === SUITE
        const file = own ? test.split('::')[0] : `${program.crate}/${program.name}`
        const id = own ? test : `${file}::${test}`
        return { ...program, file, id, test, count: 1, ignored: skipped.has(test) }
      })
    }),
  )
  return lists.flat()
}

async function names({ program, cwd }, ...more) {
  const { stdout } = await exec(program, ['--list', '--format', 'terse', ...more], {
    cwd,
    maxBuffer: 2 ** 26,
    timeout: LIST_LIMIT,
  })
  return [...stdout.matchAll(/^(.*): test$/gm)].map((found) => found[1])
}

/**
 * The Rust sources of the checkout that name a file of the Launcher's frontend, among them those of
 * the tests that read it.
 */
export function namingFrontend(root = '.') {
  const { status, stdout, stderr } = spawnSync(
    'git',
    ['-C', root, 'grep', '--untracked', '--no-color', '-lF', 'launcher/src/', '--', '*.rs'],
    { encoding: 'utf8' },
  )
  // 1 says that none does.
  if (status > 1) throw new Error(stderr)
  return stdout.split('\n').filter(Boolean)
}

/**
 * Whether the tests of `file` read the Launcher's frontend, by the sources `naming` it: the
 * Launcher's do, whose window it is; a file of ya-line's does when it names it, or what the files
 * share does; and another program of a crate's when any source of the crate's does.
 */
export function readsFrontend(naming, file) {
  const [crate, program] = file.split('/')
  const tests = 'crates/ya-line/tests/'
  if (crate === 'launcher') return true
  const its = program ? [`crates/${crate}/`] : [`${tests}${file}.rs`, `${tests}common/`]
  return naming.some((source) => its.some((place) => source.startsWith(place)))
}

/** Whether `test` starts real Wine, by the table: one of ya-line's files or of another crate's. */
export function onWine(table, { file, id }) {
  const entry = table.get(file)
  return entry !== undefined && (entry.kind === 'wine' || entry.wine.has(id.slice(file.length + 2)))
}

/** Whether any test that `name` names starts real Wine: a whole file's, or the one test it names. */
export function namesWine(table, name) {
  const [file, test] = name.split('::')
  if (test) return onWine(table, { file, id: name })
  const entry = table.get(file)
  return entry !== undefined && (entry.kind === 'wine' || entry.wine.size > 0)
}

/**
 * The tests of `tests` that a run takes: with `quick`, every one that starts no real Wine, but
 * those whose file `passed` says passed before; with `whole`, every one; and those `named`, a file or
 * a test. An ignored one needs what most runs do not have, and is taken only when its file is in
 * `given`: the files whose needs this run meets.
 */
export function chosen(tests, options) {
  const { table, quick = false, whole = false, named = [], given = new Set() } = options
  const { passed = () => false } = options
  const wanted = new Set(named)
  return tests.filter((test) => {
    if (test.ignored && !given.has(test.file)) return false
    if (whole || wanted.has(test.file) || wanted.has(test.id)) return true
    return quick && !test.ignored && !onWine(table, test) && !passed(test.file)
  })
}

/**
 * The test of ya-line's suite that makes what `test`, one on real Wine, may start from: the template
 * of the prepared Environment for its Bench kind, sway's when its name says so. One whose name does
 * not say makes the template itself, if it is not there. None for another crate's tests, which have
 * no prepared Environment.
 */
export function makerOf({ file, id }) {
  if (file.includes('/')) return undefined
  return `prepared::the_template_of_${id.includes('sway') ? 'a_sway' : 'an_x11'}_bench_is_made`
}

/**
 * The templates of `store` that another test than their makers made, a line each: one whose Bench
 * gives a key of its own puts its template in the place of the one the tests beside it use, which
 * costs an install each time and can fail them.
 */
export function madeAgain(store) {
  const templates = fs.existsSync(store) ? fs.readdirSync(store).sort() : []
  return templates
    .map((name) => path.join(store, name, 'current/made'))
    .filter((file) => fs.existsSync(file))
    .map((file) => fs.readFileSync(file, 'utf8').trim().split(' '))
    .filter(([test]) => !test.startsWith('prepared::the_template_of_'))
    .map(([test, seconds]) => `${test}, in ${duration(Number(seconds))}`)
}

/** How long `test` may take, in seconds, when it took `last` the last time it passed. */
export function limitOf(last) {
  return last === undefined ? UNKNOWN_LIMIT : Math.max(LEAST_LIMIT, Math.ceil(last * 4))
}

/** The command that runs `test` and no other. */
export function commandOf({ program, unit, test, ignored }) {
  return unit ? [program] : [program, '--exact', test, ...(ignored ? ['--ignored'] : [])]
}

/**
 * Whether `log`, what the process of `test` printed, says that every test it was to run passed: a
 * name that matches no test makes a process that runs none, and succeeds.
 */
export function ranWhole({ count }, log) {
  const found = [...log.matchAll(/^test result: ok\. (\d+) passed; 0 failed; (\d+) ignored;/gm)].at(
    -1,
  )
  return (
    found !== undefined && Number(found[1]) > 0 && Number(found[1]) + Number(found[2]) === count
  )
}
