// The parts of the check (docs/checks.md): what each runs, what it waits for and what it reads.

import { execFile } from 'node:child_process'
import fs from 'node:fs'
import path from 'node:path'
import { promisify } from 'node:util'

const exec = promisify(execFile)

/** The parts the runner itself knows by name. */
export const BUILD = 'rust test programs'
export const STATIC_BUILD = 'static build of ya-line'
export const TESTS = 'the tests'
/** The share of the tests that a change to the frontend alone leaves out. */
export const OTHER_TESTS = "the tests that read nothing of the Launcher's frontend"

/** The machine the AppImage's static build of ya-line is for, as Cargo names it. */
const MUSL = 'x86_64-unknown-linux-musl'
/** How the static build is made here: Cargo.toml says what it leaves out of a release build. */
const STATIC_PROFILE = 'static-check'
export const staticBinary = (target) => path.join(target, MUSL, STATIC_PROFILE, 'ya-line')

/**
 * What Cargo, rustc, Clippy and rustfmt would take their settings from, were it at the root of the
 * checkout: they look for it above whatever they work on.
 */
const RUST = [
  '.cargo/',
  'rust-toolchain',
  'clippy.toml',
  '.clippy.toml',
  'rustfmt.toml',
  '.rustfmt.toml',
]
/** What the Launcher's frontend is made from, checked by and tested on, and Prettier's settings. */
const FRONTEND = {
  of: ['launcher/', 'compatibility/', 'crates/ya-line/tests/vectors/', '.editorconfig'],
  not: ['launcher/src-tauri/'],
}
/** What Cargo builds the workspace from, its tests included. */
const CRATES = {
  of: [
    ...RUST,
    ...['Cargo.toml', 'Cargo.lock', 'crates/', 'launcher/src-tauri/', 'compatibility/', 'LICENSE'],
  ],
}
/** What the tests read: everything but writing, of which three documents are held to the code. */
const TESTED = {
  of: ['', 'docs/doctor.md', 'docs/error-codes.md', 'docs/records.md'],
  not: [
    'docs/',
    'launcher/tests/',
    '.github/',
    'README',
    'CHANGELOG',
    'CONTRIBUTING',
    'CONTEXT',
    'CLAUDE',
    'SECURITY',
  ],
}

/** What the tests read that read nothing of the Launcher's frontend. */
const TESTED_BESIDE_IT = {
  of: [...TESTED.of, 'launcher/src-tauri/'],
  not: [...TESTED.not, 'launcher/'],
}

const npm = (script) => ['npm', '--prefix', 'launcher', 'run', '--silent', script]
const clippy = (...args) => [
  'cargo',
  'clippy',
  ...args,
  '--locked',
  '--all-targets',
  '--',
  '-D',
  'warnings',
]

/**
 * The parts, in the order they start in while there is room: the tests and what they wait for
 * first, as they wait most of their time, then what takes longest, which fills the processors
 * meanwhile. Each has its commands (`commands`), run one after another, or a function (`does`); the
 * parts it waits for (`after`); what it reads (`reads`), when the quick check may leave it out as
 * passed on the same files, for which that must name every file its commands open, as
 * `strace -f -y -e trace=openat` shows them; a share of it that reads less, and may be left out by
 * itself (`share`, its name and what it reads); what it makes (`makes`); what it adds to its
 * commands' environment (`env`); how much it gives way to other work (`nice`); whether it only makes
 * ready for others (`prepares`), so that it runs only when one of them does; and whether it runs work
 * of its own side by side, as the machine has room (`pools`).
 *
 * `target` is Cargo's target directory, and `messages` the file Cargo's messages of the test
 * programs' build go to. With `suiteOnly`, only ya-line's own test program is built, which needs no
 * built frontend; with `shipped`, a static build of ya-line, as the AppImage ships, is made too;
 * with `wine`, the test assets hold the overlay of the pinned Runtime too, which only the tests on
 * real Wine install, and which Docker builds; with `whole`, the browser tests run in every language.
 * Lints and workspaces of their own build in a directory of their own, as Cargo does one thing at a
 * time in each.
 */
export function partsOf({
  target,
  messages,
  suiteOnly = false,
  shipped = false,
  wine = false,
  whole = false,
}) {
  const inTarget = (name) => ['--target-dir', path.join(target, name)]
  const checker = ['--manifest-path', 'packaging/check/Cargo.toml', ...inTarget('packaging-check')]
  const standIn = ['--manifest-path', 'standin/Cargo.toml', ...inTarget('stand-in-build')]
  return [
    { name: 'launcher packages', does: launcherPackages, prepares: true },
    {
      // The Launcher window's Rust crate embeds the built frontend.
      name: 'launcher build',
      after: ['launcher packages'],
      commands: [npm('build')],
      reads: FRONTEND,
      makes: ['launcher/dist/index.html', 'launcher/dist-packages.json'],
    },
    {
      // Every test program in one build, so that Cargo resolves each crate's features once: a
      // package built by itself (`-p`) can get others, and builds its dependencies again for them.
      name: BUILD,
      after: suiteOnly ? [] : ['launcher build'],
      commands: [
        [
          ...['cargo', 'test', '--workspace', '--locked', '--no-run'],
          ...[
            '--message-format',
            'json-render-diagnostics',
            ...(suiteOnly ? ['--test', 'suite'] : []),
          ],
        ],
      ],
      out: messages,
      prepares: true,
    },
    { name: 'stand-in build', commands: [['scripts/build-stand-in', '--here']], prepares: true },
    {
      // The tests serve the Runtime's archive, among others, from a Bench's local server.
      name: 'test assets',
      after: [BUILD],
      commands: [['scripts/fetch-test-assets', ...(wine ? [] : ['--without-overlay'])]],
      env: { YA_LINE_BUILT: path.join(target, 'debug/ya-line') },
      prepares: true,
    },
    {
      name: TESTS,
      after: [BUILD, 'stand-in build', 'test assets'],
      reads: TESTED,
      share: { name: OTHER_TESTS, reads: TESTED_BESIDE_IT },
      pools: true,
    },
    shipped && {
      // Many tests wait for it.
      name: STATIC_BUILD,
      commands: [
        [
          ...['cargo', 'build', '--profile', STATIC_PROFILE, '--locked'],
          ...['-p', 'ya-line', '--target', MUSL],
        ],
      ],
    },
    {
      name: 'rust lints',
      after: ['launcher build'],
      commands: [clippy('--workspace', ...inTarget('lints'))],
      reads: CRATES,
      nice: 10,
    },
    {
      name: 'launcher browser',
      after: ['launcher packages'],
      does: launcherBrowser,
      prepares: true,
    },
    {
      // With a browser for each core, but for half of them in the whole check: the tests on real
      // Wine take longer than these there, and pass more surely beside fewer.
      name: 'launcher browser tests',
      after: ['launcher browser'],
      commands: [[...npm('test:e2e'), ...(whole ? ['--', '--workers=50%'] : [])]],
      env: whole ? { YA_LINE_E2E_LANGUAGES: 'all' } : {},
      reads: FRONTEND,
      nice: 10,
    },
    {
      name: "the release check's logic",
      commands: [['scripts/release-check', '--self-test']],
      // Its parts are named after the version and the distributions there are.
      reads: { of: ['scripts/', 'Cargo.toml', 'container/desktop/images'] },
    },
    {
      name: 'launcher types',
      after: ['launcher packages'],
      commands: [npm('typecheck')],
      reads: FRONTEND,
      nice: 10,
    },
    {
      name: 'launcher unit tests',
      after: ['launcher packages'],
      commands: [npm('test:unit')],
      reads: FRONTEND,
      nice: 10,
    },
    {
      name: 'launcher lints',
      after: ['launcher packages'],
      commands: [npm('lint')],
      reads: FRONTEND,
      nice: 10,
    },
    {
      name: 'launcher formatting',
      after: ['launcher packages'],
      commands: [npm('format:check')],
      reads: FRONTEND,
      nice: 10,
    },
    {
      name: 'launcher built alike for the AppImage and the checks',
      does: launcherBuiltAlike,
      reads: CRATES,
    },
    {
      // Three workspaces: ya-line's; the Stand-in's, a Windows program; and that of the checks of
      // the AppImage's build, which has no dependency.
      name: 'rust formatting',
      commands: ['Cargo.toml', 'standin/Cargo.toml', 'packaging/check/Cargo.toml'].map(
        (manifest) => [...['cargo', 'fmt', '--manifest-path', manifest, '--all', '--', '--check']],
      ),
      reads: {
        of: [
          ...RUST,
          ...['Cargo.toml', 'crates/', 'launcher/src-tauri/', 'standin/', 'packaging/check/'],
        ],
      },
      nice: 10,
    },
    {
      name: 'stand-in lints',
      commands: [clippy(...standIn, '--target', 'x86_64-pc-windows-gnu')],
      reads: { of: [...RUST, 'standin/'] },
      nice: 10,
    },
    {
      name: 'packaging checks',
      commands: [
        clippy(...checker),
        ['cargo', 'test', ...checker, '--locked'],
        ['node', '--test', 'packaging/appimage/components.test.mjs'],
      ],
      // And what names where the AppImage's build fetches from (packaging/check/src/inputs.rs).
      reads: {
        of: [
          ...RUST,
          ...[
            'packaging/',
            'Cargo.lock',
            'launcher/package-lock.json',
            'launcher/.npmrc',
            '.npmrc',
          ],
          ...['crates/ya-line/src/runtime/manifest.toml', 'container/Dockerfile'],
          ...['scripts/build-container', 'scripts/build-runtime-overlay'],
        ],
      },
      nice: 10,
    },
    {
      name: "the check's own logic",
      commands: [['node', '--test', 'scripts/checks/*.test.mjs']],
      // Its plans read the whole checkout, but nothing it holds them to depends on more than this.
      reads: {
        of: [
          ...['scripts/', 'container/Dockerfile', 'container/check.Dockerfile'],
          'packaging/check/src/',
        ],
      },
    },
    { name: 'test selection map', commands: [['scripts/check-select', '--self-test']] },
    // The READMEs' tables of desktops are made from docs/desktops.md; a change to one alone fails.
    { name: "READMEs' tables of desktops", commands: [['scripts/desktop-table', '--check']] },
  ].filter(Boolean)
}

/**
 * Installs the Launcher window's packages when they are missing or older than the package list or
 * the lock file. `npm ci` itself refuses a lock file that no longer matches the list.
 */
async function launcherPackages(command) {
  const time = (file) => fs.statSync(file, { throwIfNoEntry: false })?.mtimeMs ?? 0
  const installed = time('launcher/node_modules/.package-lock.json')
  const wanted = Math.max(time('launcher/package.json'), time('launcher/package-lock.json'))
  return installed >= wanted ? { passed: true } : command(['npm', '--prefix', 'launcher', 'ci'])
}

/**
 * Installs the browser the browser tests run in, in the version the lock file names, unless it is
 * where Playwright says it belongs: in the check container's home volume, which a new machine, or
 * a volume of a new name, starts without.
 */
async function launcherBrowser(command) {
  const [npm, ...install] = [
    ...['npm', '--prefix', 'launcher', 'exec', '--'],
    ...['playwright', 'install', '--only-shell', 'chromium'],
  ]
  const { stdout } = await exec(npm, [...install, '--dry-run'])
  const places = [...stdout.matchAll(/Install location: +(.*)$/gm)].map((found) => found[1])
  const there = places.every((place) => fs.existsSync(path.join(place, 'INSTALLATION_COMPLETE')))
  return places.length > 0 && there ? { passed: true } : command([npm, ...install])
}

/**
 * The window the checks test is the one the AppImage ships: built by itself, as
 * `scripts/build-appimage` builds it, and with the workspace's other packages and the development
 * dependencies, as the checks build it, Cargo resolves every crate the window is built from with
 * the same features. Cargo gives a crate the features of every package built with it; the
 * Launcher's manifest asks for those the other packages turn on.
 */
async function launcherBuiltAlike() {
  const { stdout } = await exec('rustc', ['-vV'])
  const host = /^host: (.*)$/m.exec(stdout)[1]
  const [alone, checked] = await Promise.all([
    launcherCrates(host, '-p', 'ya-line-launcher', '-e', 'normal,build'),
    launcherCrates(host, '--workspace', '-e', 'normal,build,dev'),
  ])
  const lines = [
    ...[...alone].filter((crate) => !checked.has(crate)).map((crate) => `built alone:    ${crate}`),
    ...[...checked].filter((crate) => !alone.has(crate)).map((crate) => `in the checks:  ${crate}`),
  ]
  if (alone.size > 0 && lines.length === 0) return { passed: true }
  lines.push(
    alone.size === 0
      ? 'cargo tree named no crate the Launcher is built from'
      : 'The Launcher the AppImage builds is not the one the checks test: in ' +
          "launcher/src-tauri/Cargo.toml, ask for the features the checks' build has",
  )
  return { passed: false, said: lines.join('\n') }
}

/**
 * The crates the Launcher window is built from, its normal and build dependencies and theirs, each
 * with its features, as Cargo resolves them for a build of the packages `args` select. Host and
 * target are told apart as Cargo builds them only when the target is named.
 */
async function launcherCrates(host, ...args) {
  const { stdout } = await exec(
    'cargo',
    [
      'tree',
      '--locked',
      '--no-dedupe',
      '--charset',
      'ascii',
      '--target',
      host,
      '-f',
      '{p} | {f}',
      ...args,
    ],
    { maxBuffer: 2 ** 28 },
  )
  const crates = new Set()
  let within = false
  for (const line of stdout.split('\n')) {
    if (line.startsWith('ya-line-launcher ')) within = true
    else if (line.startsWith('[dev-dependencies]') || !/^[ |`[]/.test(line)) within = false
    else if (within && !/^[|` -]*\[/.test(line)) crates.add(line.replace(/^[|` -]*/, ''))
  }
  return crates
}
