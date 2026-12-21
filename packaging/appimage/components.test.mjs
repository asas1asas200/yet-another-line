// Tests of the list of what the AppImage carries (components.mjs), on an AppDir, a checkout and a
// machine's package records made up here: `node --test packaging/appimage/components.test.mjs`.

import assert from 'node:assert/strict'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { after, test } from 'node:test'

import {
  buildId,
  components,
  dpkgOwners,
  licenceIds,
  licencesIn,
  ownerOf,
  runtimesOf,
  sameFile,
  sourceOf,
} from './components.mjs'

/** The folders the tests made, which go as they end. */
const made = []
after(() => made.forEach((dir) => fs.rmSync(dir, { recursive: true })))

/** A new folder for a test. */
function folder() {
  made.push(fs.mkdtempSync(path.join(os.tmpdir(), 'ya-line-components-')))
  return made.at(-1)
}

/** Writes each file of `files` (path: content) under `dir`. */
function lay(dir, files) {
  for (const [file, content] of Object.entries(files)) {
    fs.mkdirSync(path.dirname(path.join(dir, file)), { recursive: true })
    fs.writeFileSync(path.join(dir, file), content)
  }
}

/** A small x86-64 ELF file that carries the build ID `id` (hex), with `rest` after it. */
function elf(id, rest = '') {
  const descSize = id.length / 2
  const note = Buffer.alloc(16 + descSize)
  note.writeUInt32LE(4, 0)
  note.writeUInt32LE(descSize, 4)
  note.writeUInt32LE(3, 8)
  note.write('GNU\0', 12, 'latin1')
  Buffer.from(id, 'hex').copy(note, 16)
  const header = Buffer.alloc(64)
  header.writeUInt32BE(0x7f454c46, 0)
  header[4] = 2
  header[5] = 1
  header[6] = 1
  header.writeBigUInt64LE(64n, 32)
  header.writeUInt16LE(56, 54)
  header.writeUInt16LE(1, 56)
  const program = Buffer.alloc(56)
  program.writeUInt32LE(4, 0)
  program.writeBigUInt64LE(BigInt(64 + 56), 8)
  program.writeBigUInt64LE(BigInt(note.length), 32)
  return Buffer.concat([header, program, note, Buffer.from(rest)])
}

const GTK_ID = 'aa'.repeat(20)
const DEP5 = 'Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/\n\n'

/** A crate of the made-up dependency graph. */
function crate(dir, name, version, license, kinds = ['lib']) {
  const manifest = path.join(dir, 'registry', `${name}-${version}`, 'Cargo.toml')
  lay(dir, { [path.relative(dir, manifest)]: '' })
  return {
    id: `registry#${name}@${version}`,
    name,
    version,
    license,
    license_file: null,
    manifest_path: manifest,
    targets: [{ kind: kinds }],
  }
}

const normal = (pkg) => ({ pkg: pkg.id, dep_kinds: [{ kind: null, target: null }] })

/** A machine, a checkout and an AppDir that the list can be made of; `change` alters them. */
function setting(change = {}) {
  const dir = folder()
  const host = path.join(dir, 'host')
  const appdir = path.join(dir, 'ya-line.AppDir')
  const checkout = path.join(dir, 'checkout')
  lay(checkout, {
    LICENSE: 'MIT License\n',
    'container/Dockerfile':
      'ARG GTK_PLUGIN_COMMIT=dda522bce37387f1b853d9095713bfaa924c8423\n' +
      'ARG APPIMAGE_RUNTIME_RELEASE=20251108\n',
    'packaging/appimage/licences/appimage-runtime/LICENSE': 'MIT License (runtime)\n',
    'packaging/appimage/licences/appimage-runtime/zlib-LICENSE': 'zlib licence\n',
    'packaging/appimage/licences/linuxdeploy-plugin-gtk/LICENSE.txt': 'MIT (plugin)\n',
    'packaging/appimage/licences/spdx/MIT.txt': 'MIT (standard)\n',
    'packaging/appimage/licences/spdx/Apache-2.0.txt': 'Apache-2.0 (standard)\n',
    'packaging/appimage/licences/runtime/LICENSE': 'Wine is free software\n',
    'packaging/appimage/licences/runtime/COPYING.LIB': 'LGPL 2.1\n',
    'packaging/appimage/licences/runtime/wine-version': '11.21\n',
    'packaging/appimage/licences/runtime/libs/zlib/LICENSE': 'zlib (Wine)\n',
    'packaging/appimage/licences/runtime/libs/png/LICENSE': 'libpng (Wine)\n',
    'crates/ya-line/src/runtime/manifest.toml':
      '# The Runtimes.\nschema = 1\nrecommended = "kron4ek-11.21-wow64"\n\n[[runtime]]\n' +
      'id = "kron4ek-11.21-wow64"\nwine = "11.21"\n' +
      'url = "https://github.com/Kron4ek/Wine-Builds/releases/download/11.21/wine-11.21-amd64-wow64.tar.xz"\n' +
      'sha256 = "33f3c5b56b1deb8f6725539ea006f27b5d781b3b4ae6a8a1f492d8af4fb9dc83"\nsize = 3\n',
  })
  lay(host, {
    'var/lib/dpkg/info/libgtk-3-0:amd64.list':
      '/.\n/usr\n/usr/lib/x86_64-linux-gnu/libgtk-3.so.0\n' +
      '/usr/lib/x86_64-linux-gnu/gtk-3.0/3.0.0/immodules/im-xim.so\n',
    'var/lib/dpkg/info/libwebkit2gtk-4.1-0:amd64.list':
      '/usr/lib/x86_64-linux-gnu/webkit2gtk-4.1/WebKitNetworkProcess\n',
    'var/lib/dpkg/info/zlib1g:amd64.list': '/lib/x86_64-linux-gnu/libz.so.1\n',
    'var/lib/dpkg/info/libfree0:amd64.list': '/usr/lib/x86_64-linux-gnu/libfree.so.0\n',
    // Another package with a file of the same name, whose content is not the copy's.
    'var/lib/dpkg/info/libgtk-old:amd64.list': '/usr/lib/old/libgtk-3.so.0\n',
    'var/lib/dpkg/status':
      'Package: libgtk-3-0\nStatus: install ok installed\nVersion: 3.24.33-1ubuntu2.2\n\n' +
      'Package: libwebkit2gtk-4.1-0\nStatus: install ok installed\nVersion: 2.48.7-0ubuntu0.22.04.1\n\n' +
      'Package: zlib1g\nStatus: install ok installed\nVersion: 1:1.2.11.dfsg-2ubuntu9.2\n\n' +
      'Package: libfree0\nStatus: install ok installed\nVersion: 1.0-1\n',
    // The packages' files as dpkg installed them: linuxdeploy's copy of the library differs in
    // the library path it names, not in its build ID.
    'usr/lib/x86_64-linux-gnu/libgtk-3.so.0': elf(GTK_ID, 'as built'),
    'usr/lib/old/libgtk-3.so.0': elf('bb'.repeat(20), 'another'),
    'usr/lib/x86_64-linux-gnu/gtk-3.0/3.0.0/immodules/im-xim.so': 'xim',
    'usr/lib/x86_64-linux-gnu/webkit2gtk-4.1/WebKitNetworkProcess': 'webkit',
    'lib/x86_64-linux-gnu/libz.so.1': 'zlib',
    'usr/lib/x86_64-linux-gnu/libfree.so.0': 'free',
    'usr/share/doc/libgtk-3-0/copyright':
      `${DEP5}Files: *\nLicense: LGPL-2+ and LGPL-2.1+\n\nLicense: LGPL-2+\n text\n`,
    'usr/share/doc/libwebkit2gtk-4.1-0/copyright': `${DEP5}Files: *\nLicense: BSD-2-clause or LGPL-2+\n`,
    'usr/share/doc/zlib1g/copyright': `${DEP5}Files: *\nLicense: Zlib\n`,
    'usr/share/doc/libfree0/copyright': 'This package was debianized by someone.\n',
    'usr/share/doc/musl/copyright': 'musl (MIT)\n',
  })
  lay(appdir, {
    AppRun: 'ya-line',
    'usr/bin/ya-line': 'ya-line',
    'usr/bin/ya-line-launcher': 'window',
    'usr/libexec/ya-line/start-window': 'start',
    'ya-line.desktop': '',
    'apprun-hooks/linuxdeploy-plugin-gtk.sh': 'hook',
    'usr/lib/libgtk-3.so.0': elf(GTK_ID, 'with the AppDir library path'),
    'usr/lib/libz.so.1': 'zlib',
    'usr/lib/libfree.so.0': 'free',
    'usr/lib/gtk-3.0/3.0.0/immodules/im-xim.so': 'xim',
    'usr/lib/gtk-3.0/3.0.0/immodules.cache': 'made',
    'usr/lib/x86_64-linux-gnu/webkit2gtk-4.1/WebKitNetworkProcess': 'webkit',
    // linuxdeploy's copy of a package's copyright file, which is no file of its own.
    'usr/share/doc/libgtk-3-0/copyright': 'as linuxdeploy copied it',
  })
  const anyhow = crate(dir, 'anyhow', '1.0.98', 'MIT OR Apache-2.0')
  lay(path.dirname(anyhow.manifest_path), { 'LICENSE-MIT': 'MIT (anyhow)', 'README.md': 'no' })
  const derive = crate(dir, 'serde_derive', '1.0.230', 'MIT OR Apache-2.0', ['proc-macro'])
  const syn = crate(dir, 'syn', '2.0.110', 'MIT OR Apache-2.0')
  const cc = crate(dir, 'cc', '1.2.0', 'MIT OR Apache-2.0')
  const tempfile = crate(dir, 'tempfile', '3.27.0', 'MIT OR Apache-2.0')
  // A crate whose source has no licence text: the standard ones stand in.
  const tauri = crate(dir, 'tauri', '2.11.6', 'Apache-2.0 OR MIT')
  // One that keeps its texts as REUSE does.
  const reuse = crate(dir, 'reused', '0.1.0', 'MIT')
  lay(path.dirname(reuse.manifest_path), { 'LICENSES/MIT.txt': 'MIT (reused)' })
  const yaLine = { ...crate(dir, 'ya-line', '0.1.0', 'MIT'), id: 'path#ya-line@0.1.0' }
  const launcher = {
    ...crate(dir, 'ya-line-launcher', '0.1.0', 'MIT'),
    id: 'path#ya-line-launcher@0.1.0',
  }
  const packages = [anyhow, derive, syn, cc, tempfile, tauri, reuse, yaLine, launcher]
  const nodes = [
    {
      id: yaLine.id,
      deps: [
        normal(anyhow),
        normal(derive),
        { pkg: cc.id, dep_kinds: [{ kind: 'build', target: null }] },
        { pkg: tempfile.id, dep_kinds: [{ kind: 'dev', target: null }] },
      ],
    },
    { id: derive.id, deps: [normal(syn)] },
    { id: launcher.id, deps: [normal(yaLine), normal(tauri), normal(reuse)] },
  ]
  const metadata = { packages, workspace_members: [yaLine.id, launcher.id], resolve: { nodes } }
  const frontendDir = path.join(dir, 'node_modules/vue')
  lay(frontendDir, { LICENSE: 'MIT (vue)' })
  const frontend = [{ name: 'vue', version: '3.5.47', license: 'MIT', dir: frontendDir }]
  const sysroot = path.join(dir, 'rust')
  lay(sysroot, {
    'share/doc/rust/licenses/MIT.txt': 'MIT (rust)',
    'share/doc/rust/LICENSE-APACHE': 'Apache (rust, the older place)',
    'share/doc/rust/COPYRIGHT-library.html': '<p>library</p>',
    'share/doc/rust/COPYRIGHT.html': '<p>the whole toolchain</p>',
  })
  const options = { appdir, checkout, host, rust: { version: '1.100.1', sysroot } }
  change.apply?.({ dir, host, appdir, checkout, metadata, frontend, sysroot })
  const write = (name, value) => {
    const file = path.join(dir, name)
    fs.writeFileSync(file, JSON.stringify(value))
    return file
  }
  return {
    ...options,
    yaLineMetadata: write('metadata-ya-line.json', metadata),
    windowMetadata: write('metadata-window.json', metadata),
    frontend: write('frontend.json', frontend),
  }
}

const list = (appdir) =>
  fs
    .readFileSync(path.join(appdir, 'usr/share/ya-line/components.tsv'), 'utf8')
    .trimEnd()
    .split('\n')
    .map((line) => line.split('\t'))

test('the list names every component the AppDir carries, by group, with its licence', () => {
  const options = setting()
  const { problems } = components(options)
  assert.deepEqual(problems, [])
  const rows = list(options.appdir)
  const names = (group) => rows.filter((row) => row[0] === group).map((row) => row[1])
  // The crates a program is made of: no procedural macro, nor what only one reaches, nor build or
  // development dependencies.
  assert.deepEqual(names('ya-line'), ['anyhow', 'ya-line', 'Rust standard library', 'musl'])
  assert.deepEqual(names('window'), [
    'anyhow',
    'reused',
    'tauri',
    'ya-line',
    'ya-line-launcher',
    'Rust standard library',
  ])
  assert.deepEqual(names('frontend'), ['vue'])
  assert.deepEqual(names('library'), ['libfree0', 'libgtk-3-0', 'libwebkit2gtk-4.1-0', 'zlib1g'])
  assert.deepEqual(names('image'), ['AppImage runtime', 'linuxdeploy-plugin-gtk'])
  // In the groups' order, each row with its four fields.
  assert.deepEqual(
    [...new Set(rows.map((row) => row[0]))],
    ['ya-line', 'window', 'frontend', 'library', 'image'],
  )
  const row = (name) => rows.find((r) => r[1] === name)
  assert.deepEqual(row('libgtk-3-0'), ['library', 'libgtk-3-0', '3.24.33-1ubuntu2.2', 'LGPL-2+, LGPL-2.1+'])
  assert.deepEqual(row('zlib1g'), ['library', 'zlib1g', '1:1.2.11.dfsg-2ubuntu9.2', 'Zlib'])
  assert.equal(row('libwebkit2gtk-4.1-0')[3], 'BSD-2-clause, LGPL-2+')
  assert.equal(row('libfree0')[3], 'see its copyright file')
  assert.deepEqual(row('linuxdeploy-plugin-gtk'), ['image', 'linuxdeploy-plugin-gtk', 'dda522bce373', 'MIT'])
  assert.equal(row('AppImage runtime')[2], '20251108')
  // The texts: each crate's from its source, its REUSE folder's too, the standard ones for one
  // that has none, ya-line's own licence for the workspace's, Rust's for programs and not the
  // toolchain's, the runtime's with those of what is linked into it, and every package's copyright
  // file where linuxdeploy puts them, the one it put there left as it was.
  const licences = path.join(options.appdir, 'usr/share/ya-line/licences')
  const read = (file) => fs.readFileSync(path.join(licences, file), 'utf8')
  assert.equal(read('ya-line/anyhow-1.0.98/LICENSE-MIT'), 'MIT (anyhow)')
  assert.ok(!fs.existsSync(path.join(licences, 'ya-line/anyhow-1.0.98/README.md')))
  assert.equal(read('window/reused-0.1.0/MIT.txt'), 'MIT (reused)')
  assert.equal(read('window/tauri-2.11.6/MIT.txt'), 'MIT (standard)\n')
  assert.equal(read('window/tauri-2.11.6/Apache-2.0.txt'), 'Apache-2.0 (standard)\n')
  assert.equal(read('window/ya-line-launcher-0.1.0/LICENSE'), 'MIT License\n')
  assert.equal(read('rust-1.100.1/COPYRIGHT-library.html'), '<p>library</p>')
  assert.equal(read('rust-1.100.1/MIT.txt'), 'MIT (rust)')
  assert.equal(read('rust-1.100.1/Apache-2.0.txt'), 'Apache (rust, the older place)')
  assert.ok(!fs.existsSync(path.join(licences, 'rust-1.100.1/COPYRIGHT.html')))
  assert.equal(read('ya-line/musl/copyright'), 'musl (MIT)\n')
  assert.equal(read('frontend/vue-3.5.47/LICENSE'), 'MIT (vue)')
  assert.equal(read('image/appimage-runtime/LICENSE'), 'MIT License (runtime)\n')
  assert.equal(read('image/appimage-runtime/zlib-LICENSE'), 'zlib licence\n')
  assert.equal(read('image/appimage-runtime/musl-copyright'), 'musl (MIT)\n')
  const doc = (pkg) => fs.readFileSync(path.join(options.appdir, 'usr/share/doc', pkg, 'copyright'), 'utf8')
  assert.equal(doc('zlib1g'), `${DEP5}Files: *\nLicense: Zlib\n`)
  assert.equal(doc('libgtk-3-0'), 'as linuxdeploy copied it')
  for (const file of ['usr/share/ya-line/components.tsv', 'usr/share/doc/zlib1g/copyright']) {
    assert.equal(fs.statSync(path.join(options.appdir, file)).mode & 0o777, 0o644, file)
  }
})

test('a file of no package, or not the file a package installed, fails it, as missing texts do', () => {
  const options = setting({
    apply({ host, appdir, metadata, sysroot }) {
      lay(appdir, { 'usr/lib/libmystery.so.2': 'who' })
      // The name of zlib's library, not its content.
      lay(appdir, { 'usr/lib/libz.so.1': 'something else' })
      fs.rmSync(path.join(host, 'usr/share/doc/libfree0/copyright'))
      fs.rmSync(path.join(sysroot, 'share/doc/rust/COPYRIGHT-library.html'))
      metadata.packages.find((p) => p.name === 'anyhow').license = null
      metadata.packages.find((p) => p.name === 'tauri').license = 'BSL-1.0'
    },
  })
  const { problems } = components(options)
  const has = (text) => assert.ok(problems.some((p) => p.startsWith(text)), problems.join('\n'))
  has('usr/lib/libmystery.so.2: no package dpkg knows has this file')
  has('usr/lib/libz.so.1: no package dpkg knows has this file')
  has('libfree0: no copyright file')
  has('Rust: no licence text at')
  has('ya-line anyhow: no licence')
  has('window anyhow: no licence')
  has('window tauri: no licence text of its own, and no standard text kept for BSL-1.0')
})

test('a group without any component fails it', () => {
  const options = setting({
    apply({ frontend }) {
      frontend.length = 0
    },
  })
  assert.deepEqual(components(options).problems, ['no component of frontend is listed'])
})

test('a file belongs to the package whose file of its name it is, at its path or most of it', () => {
  const dir = folder()
  lay(dir, {
    'var/lib/dpkg/info/a.list': '/usr/lib/x86_64-linux-gnu/gtk-3.0/modules/libm.so\n',
    'var/lib/dpkg/info/b.list': '/usr/lib/x86_64-linux-gnu/gtk-2.0/modules/libm.so\n',
    'var/lib/dpkg/info/c.list': '/usr/lib/x86_64-linux-gnu/libtwin.so.1\n',
    'var/lib/dpkg/info/d.list': '/usr/lib/i386-linux-gnu/libtwin.so.1\n',
    'var/lib/dpkg/info/e.list': '/usr/lib/x86_64-linux-gnu/webkit2gtk-4.1/MiniBrowser\n',
    'var/lib/dpkg/info/f.list': '/opt/f/usr/lib/x86_64-linux-gnu/webkit2gtk-4.1/MiniBrowser\n',
  })
  const owners = dpkgOwners(dir)
  const any = () => true
  assert.equal(ownerOf('usr/lib/gtk-3.0/modules/libm.so', owners, any), 'a')
  assert.equal(ownerOf('usr/lib/gtk-2.0/modules/libm.so', owners, any), 'b')
  // A file at the path a package installed it at is that package's, however well another's fits.
  assert.equal(ownerOf('usr/lib/x86_64-linux-gnu/webkit2gtk-4.1/MiniBrowser', owners, any), 'e')
  // Two packages fit as well as each other: neither.
  assert.equal(ownerOf('usr/lib/libtwin.so.1', owners, any), null)
  // Unless only one of them has the file's content.
  const only = (pathOf) => pathOf.includes('x86_64')
  assert.equal(ownerOf('usr/lib/libtwin.so.1', owners, only), 'c')
  assert.equal(ownerOf('usr/lib/libnone.so', owners, any), null)
})

test('a copy is its original by build ID for a program or library, by bytes for anything else', () => {
  const dir = folder()
  lay(dir, {
    original: elf(GTK_ID, 'as built'),
    patched: elf(GTK_ID, 'with another library path'),
    other: elf('cc'.repeat(20), 'as built'),
    text: 'a typelib',
    'text-copy': 'a typelib',
    'text-changed': 'a typelib, changed',
  })
  const at = (name) => path.join(dir, name)
  assert.equal(buildId(fs.readFileSync(at('original'))), GTK_ID)
  assert.equal(buildId(Buffer.from('not an ELF file at all, nor long enough to be one')), null)
  assert.ok(sameFile(at('patched'), at('original')))
  assert.ok(!sameFile(at('other'), at('original')))
  assert.ok(sameFile(at('text-copy'), at('text')))
  assert.ok(!sameFile(at('text-changed'), at('text')))
  assert.ok(!sameFile(at('text'), at('missing')))
})

test('a machine-readable copyright file gives its licences once each, a free one a pointer', () => {
  assert.equal(
    licencesIn(`${DEP5}Files: *\nLicense: GPL-2+ with Autoconf exception or MIT\n\nLicense: MIT\n`),
    'GPL-2+ with Autoconf exception, MIT',
  )
  assert.equal(licencesIn('Copyright 1998 someone\n'), 'see its copyright file')
  assert.equal(licencesIn(`${DEP5}Files: *\nCopyright: someone\n`), 'see its copyright file')
})

test('an SPDX expression names its licences, in either of the forms crates use, without exceptions', () => {
  assert.deepEqual(licenceIds('MIT OR Apache-2.0'), ['MIT', 'Apache-2.0'])
  assert.deepEqual(licenceIds('MIT/Apache-2.0'), ['MIT', 'Apache-2.0'])
  assert.deepEqual(licenceIds('(MIT OR Apache-2.0) AND Unicode-3.0'), ['MIT', 'Apache-2.0', 'Unicode-3.0'])
  assert.deepEqual(licenceIds('Apache-2.0 WITH LLVM-exception OR MIT'), ['Apache-2.0', 'MIT'])
})

test('the full variant lists the Runtime it carries, with its texts and the source of its build', () => {
  const options = setting({
    apply({ appdir }) {
      lay(appdir, { 'usr/share/ya-line/runtimes/wine-11.21-amd64-wow64.tar.xz': 'the archive' })
    },
  })
  const { problems } = components(options)
  assert.deepEqual(problems, [])
  const rows = list(options.appdir)
  assert.deepEqual(rows.at(-1), [
    'runtime',
    'Wine',
    '11.21',
    'LGPL-2.1-or-later, with the libraries its source bundles under their own terms',
    'https://dl.winehq.org/wine/source/11.x/wine-11.21.tar.xz, built by https://github.com/Kron4ek/Wine-Builds/releases/tag/11.21',
  ])
  // Every other row has its four fields alone.
  assert.ok(rows.slice(0, -1).every((row) => row.length === 4))
  const licences = path.join(options.appdir, 'usr/share/ya-line/licences/runtime/wine-11.21')
  assert.equal(fs.readFileSync(path.join(licences, 'COPYING.LIB'), 'utf8'), 'LGPL 2.1\n')
  assert.equal(fs.readFileSync(path.join(licences, 'LICENSE'), 'utf8'), 'Wine is free software\n')
  assert.equal(fs.readFileSync(path.join(licences, 'libs/zlib/LICENSE'), 'utf8'), 'zlib (Wine)\n')
  assert.equal(fs.readFileSync(path.join(licences, 'libs/png/LICENSE'), 'utf8'), 'libpng (Wine)\n')
})

test('a carried archive the manifest does not name, or texts of another Wine, fail it', () => {
  const unnamed = setting({
    apply({ appdir }) {
      lay(appdir, { 'usr/share/ya-line/runtimes/wine-9.0-amd64.tar.xz': 'another archive' })
    },
  })
  assert.deepEqual(components(unnamed).problems, [
    'usr/share/ya-line/runtimes/wine-9.0-amd64.tar.xz: no Runtime of the manifest has this archive',
    'no component of runtime is listed',
  ])
  const older = setting({
    apply({ appdir, checkout }) {
      lay(appdir, { 'usr/share/ya-line/runtimes/wine-11.21-amd64-wow64.tar.xz': 'the archive' })
      lay(checkout, { 'packaging/appimage/licences/runtime/wine-version': '11.20\n' })
    },
  })
  assert.deepEqual(components(older).problems, [
    "Wine: the texts kept are Wine 11.20's, the image carries 11.21",
  ])
})

test("an overlay of ya-line's is listed in either variant as Wine, with its texts and its source", () => {
  // The manifest names a patched Runtime with its overlay, and ya-line's source keeps the patches.
  const patched = (extra = {}, id = 'patched') =>
    setting({
      apply({ appdir, checkout }) {
        lay(appdir, { [`usr/share/ya-line/runtime-overlay/${id}/lib/wine/x86_64-unix/ntdll.so`]: 'built' })
        lay(checkout, {
          'packaging/runtime/patches/11.21/0001-a.patch': 'a patch\n',
          'crates/ya-line/src/runtime/manifest.toml':
            `schema = 1\nrecommended = "${id}"\n\n[[runtime]]\nid = "${id}"\nwine = "11.21"\n` +
            'url = "https://github.com/Kron4ek/Wine-Builds/releases/download/11.21/wine-11.21-amd64-wow64.tar.xz"\n' +
            'sha256 = "archive"\nsize = 3\n' +
            'overlay_source = "https://dl.winehq.org/wine/source/11.x/wine-11.21.tar.xz"\n' +
            'overlay_source_sha256 = "source"\n\n[[runtime.overlay]]\n' +
            'path = "lib/wine/x86_64-unix/ntdll.so"\nsha256 = "file"\nsize = 5\n',
          ...extra,
        })
      },
    })
  const options = patched()
  assert.deepEqual(components(options).problems, [])
  assert.deepEqual(list(options.appdir).at(-1), [
    'runtime',
    'Wine (ntdll, patched by ya-line)',
    '11.21',
    'LGPL-2.1-or-later',
    "https://dl.winehq.org/wine/source/11.x/wine-11.21.tar.xz, with the patches in packaging/runtime/patches/11.21 of ya-line's source",
  ])
  // An overlay of several libraries, one for each Windows architecture of some, is named by them.
  const both = patched()
  lay(both.appdir, {
    'usr/share/ya-line/runtime-overlay/patched/lib/wine/x86_64-windows/dwrite.dll': 'built',
    'usr/share/ya-line/runtime-overlay/patched/lib/wine/i386-windows/dwrite.dll': 'built',
  })
  assert.deepEqual(components(both).problems, [])
  assert.equal(list(both.appdir).at(-1)[1], 'Wine (ntdll, dwrite, patched by ya-line)')
  // A revision's overlay names its revision too, as a later one can hold the same libraries.
  const revision = patched({}, 'kron4ek-11.21-wow64-ya-line5')
  assert.deepEqual(components(revision).problems, [])
  assert.equal(list(revision.appdir).at(-1)[1], 'Wine (ntdll, patched by ya-line, ya-line5)')
  const licences = path.join(options.appdir, 'usr/share/ya-line/licences/runtime/wine-11.21')
  assert.equal(fs.readFileSync(path.join(licences, 'COPYING.LIB'), 'utf8'), 'LGPL 2.1\n')
  assert.equal(fs.readFileSync(path.join(licences, 'LICENSE'), 'utf8'), 'Wine is free software\n')

  // An overlay of no Runtime the manifest patches, one whose patches are not kept, and texts of
  // another Wine each fail it.
  const unnamed = setting({
    apply({ appdir }) {
      lay(appdir, { 'usr/share/ya-line/runtime-overlay/other/lib/x.so': 'built' })
    },
  })
  assert.deepEqual(components(unnamed).problems, [
    'usr/share/ya-line/runtime-overlay/other: no Runtime of the manifest has this overlay',
    'no component of runtime is listed',
  ])
  const unkept = patched()
  fs.rmSync(path.join(unkept.checkout, 'packaging/runtime/patches'), { recursive: true })
  assert.deepEqual(components(unkept).problems, [
    'patched: an overlay whose patches ya-line\'s source does not keep in packaging/runtime/patches/11.21',
    'no component of runtime is listed',
  ])
  const older = patched({ 'packaging/appimage/licences/runtime/wine-version': '11.20\n' })
  assert.deepEqual(components(older).problems, [
    "Wine: the texts kept are Wine 11.20's, the overlay is 11.21's",
  ])
})

test("the manifest names its Runtimes, and each build's source is found from its release", () => {
  const runtimes = runtimesOf(
    'recommended = "b"\n[[runtime]]\nid = "a"\nwine = "11.0"\nurl = "https://example.org/a.tar.xz"\n' +
      '# a comment = no field\n[[runtime]]\nid = "b"\nwine = "11.21"\n' +
      'url = "https://github.com/someone/builds/releases/download/v11.21/b.tar.xz"\n[[runtime]]\nid = "c"\n',
  )
  assert.deepEqual(
    runtimes.map((e) => e.id),
    ['a', 'b'],
  )
  // A comment is no field, even with an equals sign in it.
  assert.deepEqual(runtimes[0], { id: 'a', wine: '11.0', url: 'https://example.org/a.tar.xz' })
  // An overlay's files are not the Runtime's fields; its source is.
  const [patched] = runtimesOf(
    'recommended = "p"\n[[runtime]]\nid = "p"\nwine = "11.21"\nurl = "https://example.org/p.tar.xz"\n' +
      'sha256 = "archive"\noverlay_source = "https://example.org/wine-11.21.tar.xz"\n' +
      '[[runtime.overlay]]\npath = "lib/x.so"\nsha256 = "file"\n',
  )
  assert.equal(patched.sha256, 'archive')
  assert.equal(patched.path, undefined)
  assert.equal(patched.overlay_source, 'https://example.org/wine-11.21.tar.xz')
  assert.equal(
    sourceOf(runtimes[0]),
    'https://dl.winehq.org/wine/source/11.0/wine-11.0.tar.xz, from https://example.org/a.tar.xz',
  )
  // Release candidates and maintenance releases are in the stable folder.
  const at = (wine) => sourceOf({ id: 'x', wine, url: 'https://example.org/x.tar.xz' }).split(',')[0]
  assert.equal(at('10.0-rc1'), 'https://dl.winehq.org/wine/source/10.0/wine-10.0-rc1.tar.xz')
  assert.equal(at('10.0.2'), 'https://dl.winehq.org/wine/source/10.0/wine-10.0.2.tar.xz')
  assert.equal(at('10.13'), 'https://dl.winehq.org/wine/source/10.x/wine-10.13.tar.xz')
  // A build of patched Wine has no source this list can name.
  assert.equal(
    sourceOf({ id: 'k', wine: '11.21', url: 'https://example.org/wine-11.21-staging-tkg-amd64.tar.xz' }),
    '',
  )
  assert.equal(
    sourceOf(runtimes[1]),
    'https://dl.winehq.org/wine/source/11.x/wine-11.21.tar.xz, built by https://github.com/someone/builds/releases/tag/v11.21',
  )
})
