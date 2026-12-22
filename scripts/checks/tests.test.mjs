import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { test } from 'node:test'

import * as tests from './tests.mjs'

const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'check-tests-'))
// Not `after`, which runs once the tests before this file's own `await` are done.
process.on('exit', () => fs.rmSync(dir, { recursive: true, force: true }))

const TABLE = `
# What each file is.
cli              quick  static
provision        quick  static       # but for:
    installs
session          wine   static
tray             wine   development
launcher/flow    wine   development
`
const table = tests.readTable(TABLE)

test('the table gives each file its kind and its build, and a quick one what it leaves out', () => {
  assert.deepEqual([...table.keys()], ['cli', 'provision', 'session', 'tray', 'launcher/flow'])
  assert.deepEqual(table.get('provision'), {
    kind: 'quick',
    build: 'static',
    wine: new Set(['installs']),
  })
  assert.deepEqual(table.get('tray'), { kind: 'wine', build: 'development', wine: new Set() })
})

test('a line of the table that does not read is refused, with its number', () => {
  const refused = [
    ['cli slow static', /line 1: not NAME, quick or wine/],
    ['cli quick', /line 1: not NAME, quick or wine/],
    ['cli quick static more', /line 1: not NAME, quick or wine/],
    ['cli quick static\ncli wine static', /line 2: the second line of that name/],
    ['tray wine static\n    one', /line 2: only a quick file leaves tests out/],
    ['    one', /line 1: only a quick file/],
    ['cli quick static\n    one two', /line 2: one test a line/],
  ]
  for (const [text, why] of refused) assert.throws(() => tests.readTable(text), why, text)
})

test('the table, the files and the suite must name the same', () => {
  const files = ['cli', 'provision', 'session', 'tray']
  const suite = 'mod common;\n\nmod cli;\nmod provision;\nmod session;\nmod tray;\n'
  const known = [
    { file: 'provision', id: 'provision::installs' },
    { file: 'launcher/flow', id: 'launcher/flow::the_flow' },
  ]
  assert.deepEqual(tests.disagreements(table, { files, suite }), [])
  assert.deepEqual(tests.disagreements(table, { files, suite, tests: known }), [])
  const own = { files, suite, tests: known.slice(0, 1) }
  assert.deepEqual(
    tests.disagreements(table, { ...own, suiteOnly: true }),
    [],
    "a build of ya-line's suite alone has no other crate's programs",
  )
  assert.deepEqual(
    tests.disagreements(table, own),
    ['scripts/check-tests names launcher/flow, which is no test file'],
    'a build of every program has',
  )
  assert.deepEqual(tests.disagreements(table, { files: [...files, 'new'], suite }), [
    'tests/new.rs is no module of tests/suite.rs',
    'tests/new.rs is not in scripts/check-tests: say whether it starts real Wine',
  ])
  assert.deepEqual(tests.disagreements(table, { files: files.slice(1), suite }), [
    'scripts/check-tests names cli, which is no test file',
  ])
  const others = [
    { file: 'provision', id: 'provision::installs_anew' },
    { file: 'launcher/window', id: 'launcher/window::opens' },
  ]
  assert.deepEqual(tests.disagreements(table, { files, suite, tests: others }), [
    'scripts/check-tests names installs, which is no test of tests/provision.rs',
    'scripts/check-tests names launcher/flow, which is no test file',
  ])
})

test("the suite's files are the directory's, but for itself and what they share", () => {
  fs.mkdirSync(path.join(dir, 'suite/common'), { recursive: true })
  for (const name of ['suite.rs', 'tray.rs', 'cli.rs', 'common/mod.rs', 'notes.md']) {
    fs.writeFileSync(path.join(dir, 'suite', name), `// ${name}\n`)
  }
  assert.deepEqual(tests.suiteOf(path.join(dir, 'suite')), {
    files: ['cli', 'tray'],
    suite: '// suite.rs\n',
  })
})

/** A test program of the shape Rust's have, which lists `names`, and `ignored` of them as such. */
function program(name, names, ignored = []) {
  const file = path.join(dir, name)
  const list = (all) => all.map((one) => `echo '${one}: test'`).join('; ') || ':'
  fs.writeFileSync(
    file,
    `#!/bin/sh\ncase " $* " in *" --ignored "*) ${list(ignored)};; *) ${list(names)};; esac\n`,
  )
  fs.chmodSync(file, 0o755)
  return file
}

function messages() {
  const manifest = (name) => {
    const file = path.join(dir, name, 'Cargo.toml')
    fs.mkdirSync(path.dirname(file), { recursive: true })
    fs.writeFileSync(file, `[package]\nname = "${name}"\n`)
    return file
  }
  const artifact = (crate, name, kind, executable, isTest = true) => ({
    ...{ reason: 'compiler-artifact', manifest_path: manifest(crate), executable },
    ...{ target: { name, kind: [kind] }, profile: { test: isTest } },
  })
  return [
    { reason: 'build-script-executed' },
    artifact('ya-line', 'ya_line', 'lib', null, false),
    artifact('ya-line', 'ya-line', 'bin', '/built/ya-line', false),
    artifact('ya-line', 'ya_line', 'lib', program('unit', ['a::b', 'c'], ['c'])),
    artifact('ya-line', 'ya-line', 'bin', program('none', [])),
    artifact(
      'ya-line',
      'suite',
      'test',
      program(
        'suite.sh',
        ['cli::help', 'provision::installs', 'tray::shows', 'tray::on_gnome'],
        ['tray::on_gnome'],
      ),
    ),
    artifact('ya-line-launcher', 'flow', 'test', program('flow', ['the_flow'])),
    artifact('ya-line-bench', 'bench', 'test', program('bench', ['starts'])),
    { reason: 'build-finished' },
  ]
    .map((message) => JSON.stringify(message))
    .join('\n')
}

const listed = await tests.testsOf(tests.programsOf(messages()))

test('the tests of a build are those its programs list, by the names --test takes', () => {
  assert.deepEqual(
    listed.map(({ id, file, count, ignored }) => [id, file, count, ignored]),
    [
      ['ya-line/lib, unit tests', 'ya-line/lib', 2, undefined],
      ['cli::help', 'cli', 1, false],
      ['provision::installs', 'provision', 1, false],
      ['tray::shows', 'tray', 1, false],
      ['tray::on_gnome', 'tray', 1, true],
      ['launcher/flow::the_flow', 'launcher/flow', 1, false],
      ['bench/bench::starts', 'bench/bench', 1, false],
    ],
  )
  assert.equal(listed[1].cwd, path.join(dir, 'ya-line'))
})

test('a run takes the tests of its mode and those named', () => {
  const taken = (options) => tests.chosen(listed, { table, ...options }).map((one) => one.id)
  const quick = ['ya-line/lib, unit tests', 'cli::help', 'bench/bench::starts']
  assert.deepEqual(taken({ quick: true }), quick)
  assert.deepEqual(taken({ quick: true, named: ['provision'] }), [
    ...['ya-line/lib, unit tests', 'cli::help', 'provision::installs', 'bench/bench::starts'],
  ])
  assert.deepEqual(taken({ named: ['tray', 'launcher/flow'] }), [
    'tray::shows',
    'launcher/flow::the_flow',
  ])
  assert.deepEqual(taken({ named: ['tray::shows'] }), ['tray::shows'])
  assert.deepEqual(
    taken({ named: ['tray::on_gnome'] }),
    [],
    'an ignored test needs what this run lacks',
  )
  const whole = taken({ whole: true })
  assert.deepEqual(
    whole,
    listed.filter((one) => !one.ignored).map((one) => one.id),
  )
  assert.deepEqual(
    taken({ whole: true, given: new Set(['tray']) }),
    listed.map((one) => one.id),
  )
})

test('the tests that read the frontend are those whose sources name a file of it', () => {
  const crate = path.join(dir, 'checkout')
  spawnSync('git', ['init', '--quiet', crate])
  // As one may have it in one's own configuration.
  spawnSync('git', ['-C', crate, 'config', 'color.ui', 'always'])
  assert.deepEqual(tests.namingFrontend(crate), [])
  for (const [name, text] of Object.entries({
    'crates/ya-line/tests/words.rs': 'include_str!("../../launcher/src/words.json")',
    'crates/ya-line/tests/cli.rs': 'include_bytes!("../../launcher/src-tauri/icon.png")',
    'crates/ya-line/src/codes.rs': '// launcher/src/codes.ts',
    'crates/ya-line/tests/notes.md': 'launcher/src/',
    'crates/bench/src/lib.rs': 'pub fn bench() {}',
  })) {
    fs.mkdirSync(path.dirname(path.join(crate, name)), { recursive: true })
    fs.writeFileSync(path.join(crate, name), `${text}\n`)
  }
  const naming = tests.namingFrontend(crate)
  assert.deepEqual(naming, ['crates/ya-line/src/codes.rs', 'crates/ya-line/tests/words.rs'])
  const read = (file) => tests.readsFrontend(naming, file)
  assert.ok(read('words') && read('ya-line/lib') && read('launcher/window'))
  assert.ok(!read('cli') && !read('bench/bench'))
  // What the files share, each of them may read.
  const shared = [...naming, 'crates/ya-line/tests/common/fixture.rs']
  assert.ok(tests.readsFrontend(shared, 'cli') && !tests.readsFrontend(shared, 'bench/bench'))
})

test('what is asked for starts real Wine when a test it names does', () => {
  for (const name of ['tray', 'tray::shows', 'launcher/flow', 'provision', 'provision::installs'])
    assert.equal(tests.namesWine(table, name), true, name)
  for (const name of ['cli', 'cli::help', 'provision::asks', 'bench/bench'])
    assert.equal(tests.namesWine(table, name), false, name)
})

test('a run takes no quick test whose file passed before, but one it is asked for', () => {
  const passed = (file) => ['cli', 'bench/bench'].includes(file)
  const taken = (options) =>
    tests.chosen(listed, { table, passed, ...options }).map((one) => one.id)
  assert.deepEqual(taken({ quick: true }), ['ya-line/lib, unit tests'])
  assert.deepEqual(taken({ quick: true, named: ['cli'] }), ['ya-line/lib, unit tests', 'cli::help'])
  assert.equal(taken({ whole: true }).length, listed.filter((one) => !one.ignored).length)
})

test('a test is run by its exact name, and must be the one that ran', () => {
  const [unit, help, , , gnome] = listed
  assert.deepEqual(tests.commandOf(unit), [unit.program])
  assert.deepEqual(tests.commandOf(help), [help.program, '--exact', 'cli::help'])
  assert.deepEqual(tests.commandOf(gnome).slice(1), ['--exact', 'tray::on_gnome', '--ignored'])
  const log = (passed, ignored, filtered) =>
    `running\n\ntest result: ok. ${passed} passed; 0 failed; ${ignored} ignored; 0 measured; ${filtered} filtered out; finished in 0.01s\n`
  assert.equal(tests.ranWhole(help, log(1, 0, 3)), true)
  assert.equal(tests.ranWhole(help, log(0, 0, 4)), false, 'no test of that name')
  assert.equal(tests.ranWhole(help, log(0, 1, 3)), false, 'it is ignored')
  assert.equal(tests.ranWhole(unit, log(1, 1, 0)), true)
  assert.equal(tests.ranWhole(unit, log(1, 0, 0)), false, 'one is missing')
  assert.equal(tests.ranWhole(help, 'it ended before its end\n'), false)
})

test('what a test on real Wine starts from is made by a test of its Bench kind, by its name', () => {
  const maker = (file, name) => tests.makerOf({ file, id: `${file}::${name}` })
  const [x11, sway] = ['an_x11', 'a_sway'].map(
    (kind) => `prepared::the_template_of_${kind}_bench_is_made`,
  )
  assert.equal(maker('tray', 'the_icon_shows_in_an_x11_bench'), x11)
  assert.equal(maker('tray', 'the_icon_shows_in_a_sway_bench'), sway)
  assert.equal(maker('session', 'a_second_start_is_refused'), x11)
  assert.equal(maker('launcher/flow', 'the_flow_in_a_sway_bench'), undefined)
})

test('a template of the prepared Environment that another test than its maker made is named', () => {
  const store = path.join(dir, 'store')
  assert.deepEqual(tests.madeAgain(store), [], 'no store, as no test needed one')
  const made = (template, text) => {
    fs.mkdirSync(path.join(store, template, 'current'), { recursive: true })
    fs.writeFileSync(path.join(store, template, 'current/made'), text)
  }
  made('ya-line-1-x11', 'prepared::the_template_of_an_x11_bench_is_made 11.1\n')
  fs.mkdirSync(path.join(store, 'ya-line-2-x11'))
  assert.deepEqual(tests.madeAgain(store), [])
  made('ya-line-1-sway', 'tray_bridge::the_bridge_stays_away_in_a_sway_bench 13.4\n')
  assert.deepEqual(tests.madeAgain(store), [
    'tray_bridge::the_bridge_stays_away_in_a_sway_bench, in 13.4 s',
  ])
})

test('a test may take four times what it took last, and never less than minutes', () => {
  assert.equal(tests.limitOf(undefined), 600)
  assert.equal(tests.limitOf(2), 300)
  assert.equal(tests.limitOf(100.2), 401)
})
