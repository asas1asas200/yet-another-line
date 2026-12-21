#!/usr/bin/env node
// Lists what ya-line's AppImage carries, each component with its version and licence, and puts
// their licence texts beside the list (docs/appimage.md). It works from the build's own data:
// Cargo's dependency graph of the two programs, the frontend build's list of the packages its
// bundle holds, the Ubuntu packages dpkg names as owners of the files linuxdeploy gathered, the
// versions the build container pins of the tools whose output the image holds, and for the full
// variant the manifest's entry for the Runtime archive it carries, with where the source of that
// build is.
//
//   node packaging/appimage/components.mjs APPDIR CHECKOUT YA_LINE_METADATA WINDOW_METADATA
//   FRONTEND
//
// YA_LINE_METADATA and WINDOW_METADATA are `cargo metadata` for the platforms of ya-line (musl) and
// of the window (glibc); FRONTEND is the `dist-packages.json` the frontend's build writes. It
// writes usr/share/ya-line/components.tsv in APPDIR, one component a line: group, name, version and
// licence, and where its source is for a component that says, separated by tabs; the texts go to
// usr/share/ya-line/licences, and to usr/share/doc for Ubuntu's packages, where linuxdeploy puts
// theirs. A crate or package whose source has no licence text gets the standard text of each
// licence it names, from packaging/appimage/licences/spdx. It fails, with every reason, when a
// component names no licence or has no text, when a file of the AppDir belongs to no package whose
// file of that name has its content (or, for a program or library that linuxdeploy changed, its
// build ID), or when a package has no copyright file. YA_LINE_COMPONENTS_HOST names where dpkg's
// records, the packages' files and their documentation are, for the tests; the build container's
// root otherwise.

import { execFileSync } from 'node:child_process'
import fs from 'node:fs'
import path from 'node:path'

/** Where the list and the texts go, inside the AppDir. */
export const OUT = 'usr/share/ya-line'
/** Where the full variant carries the Runtime's archive, inside the AppDir. */
export const CARRIED = 'usr/share/ya-line/runtimes'
/** Where each image carries ya-line's overlay of a Runtime, under the Runtime's id (ADR 0009). */
export const OVERLAY = 'usr/share/ya-line/runtime-overlay'
/** Where ya-line's source keeps the patches its overlays are built with. */
export const PATCHES = 'packaging/runtime/patches'
/** The groups, in the order the list names them; `runtime` is the full variant's alone. */
export const GROUPS = ['ya-line', 'window', 'frontend', 'library', 'image', 'runtime']

/** ya-line's own files in the AppDir, which the build puts there itself. */
const OWN = new Set([
  'AppRun',
  'usr/bin/ya-line',
  'usr/bin/ya-line-launcher',
  'usr/libexec/ya-line/start-window',
  'usr/share/applications/ya-line.desktop',
  'usr/share/icons/hicolor/128x128/apps/ya-line.png',
  'ya-line.desktop',
  'ya-line.png',
])
/** The files the GTK plugin makes from others while it builds the AppDir: caches and indexes. */
const MADE = new Set([
  'usr/share/glib-2.0/schemas/gschemas.compiled',
  'usr/lib/gdk-pixbuf-2.0/2.10.0/loaders.cache',
  'usr/lib/gtk-3.0/3.0.0/immodules.cache',
])
/** The GTK plugin's hook, which it writes into the AppDir and the window's start runs. */
const HOOK = 'apprun-hooks/linuxdeploy-plugin-gtk.sh'
/** The names licence texts go by, in a source's top folder. */
const TEXT = /^(licen[cs]e|copying|notice|copyright|unlicense)([-._].*)?$/i
/** The folder of licence texts a source laid out as REUSE has them in. */
const REUSE = 'LICENSES'

/** The version of the Rust that built the programs, and where its own files are. */
export function rustOfBuild() {
  return {
    version: execFileSync('rustc', ['--version'], { encoding: 'utf8' }).split(' ')[1] ?? '',
    sysroot: execFileSync('rustc', ['--print', 'sysroot'], { encoding: 'utf8' }).trim(),
  }
}

/** Reads the components and writes their list and texts; returns the reasons it failed. */
export function components({
  appdir,
  checkout,
  yaLineMetadata,
  windowMetadata,
  frontend,
  host,
  rust = rustOfBuild(),
}) {
  const problems = []
  const listed = []
  const out = path.join(appdir, OUT)

  const add = (group, name, version, licence, source = '') => {
    for (const [what, value] of Object.entries({ name, version, licence })) {
      if (!value || /[\t\r\n]/.test(value))
        problems.push(`${group} ${name || '?'}: no ${what} to list (${JSON.stringify(value)})`)
    }
    if (/[\t\r\n]/.test(source)) problems.push(`${group} ${name}: a source that cannot be listed`)
    listed.push({ group, name, version, licence, source })
  }
  /** Copies the licence texts of the source at `from` to `to`: those of its top folder, and its
   * REUSE folder's; returns how many. */
  const texts = (from, to) => {
    let copied = 0
    const take = (dir, keep) => {
      let names = []
      try {
        names = fs.readdirSync(dir).filter(keep)
      } catch {
        return
      }
      for (const name of names) {
        const source = path.join(dir, name)
        if (!fs.statSync(source).isFile()) continue
        put(path.join(to, name), fs.readFileSync(source))
        copied += 1
      }
    }
    take(from, (name) => TEXT.test(name))
    take(path.join(from, REUSE), () => true)
    return copied
  }
  /** Copies the standard text of each licence `expression` names to `to`, for a source that has
   * none of its own; a licence without one kept is a problem. */
  const standard = (who, expression, to) => {
    for (const id of licenceIds(expression)) {
      const text = path.join(checkout, 'packaging/appimage/licences/spdx', `${id}.txt`)
      if (fs.existsSync(text)) put(path.join(to, `${id}.txt`), fs.readFileSync(text))
      else problems.push(`${who}: no licence text of its own, and no standard text kept for ${id}`)
    }
  }
  /** Copies a text the build must have; one missing is a problem. */
  const needed = (who, from, to) => {
    if (fs.existsSync(from)) put(to, fs.readFileSync(from))
    else problems.push(`${who}: no licence text at ${from}`)
  }

  // The two programs: the crates each is made of, without the procedural macros and what only
  // they use, which run in the compiler and are no part of a program; and Rust's standard library,
  // with the C library the static ya-line links. Rust's texts are the ones for what a program built
  // with it contains, not those of the compiler, and go once for both programs.
  const docs = path.join(rust.sysroot, 'share/doc/rust')
  const rustTexts = path.join(out, 'licences', `rust-${rust.version}`)
  needed('Rust', path.join(docs, 'COPYRIGHT-library.html'), path.join(rustTexts, 'COPYRIGHT-library.html'))
  // The standard library's own licences, where rustup's toolchains keep them, or older ones did.
  for (const [id, older] of [['MIT', 'LICENSE-MIT'], ['Apache-2.0', 'LICENSE-APACHE']]) {
    const found = [path.join(docs, 'licenses', `${id}.txt`), path.join(docs, older)].find((f) =>
      fs.existsSync(f),
    )
    needed('Rust', found ?? path.join(docs, 'licenses', `${id}.txt`), path.join(rustTexts, `${id}.txt`))
  }
  for (const [group, file, root] of [
    ['ya-line', yaLineMetadata, 'ya-line'],
    ['window', windowMetadata, 'ya-line-launcher'],
  ]) {
    const metadata = JSON.parse(fs.readFileSync(file, 'utf8'))
    for (const pkg of crates(metadata, root, problems)) {
      const own = metadata.workspace_members.includes(pkg.id)
      add(group, pkg.name, pkg.version, pkg.license ?? '')
      const to = path.join(out, 'licences', group, `${pkg.name}-${pkg.version}`)
      if (own) put(path.join(to, 'LICENSE'), fs.readFileSync(path.join(checkout, 'LICENSE')))
      else if (texts(path.dirname(pkg.manifest_path), to) > 0) continue
      else if (pkg.license_file)
        needed(
          `${group} ${pkg.name}`,
          path.join(path.dirname(pkg.manifest_path), pkg.license_file),
          path.join(to, path.basename(pkg.license_file)),
        )
      else standard(`${group} ${pkg.name}`, pkg.license ?? '', to)
    }
    add(group, 'Rust standard library', rust.version, 'MIT OR Apache-2.0')
  }
  add('ya-line', 'musl', `as Rust ${rust.version} links it`, 'MIT')
  const musl = path.join(host, 'usr/share/doc/musl/copyright')
  needed('musl', musl, path.join(out, 'licences/ya-line/musl/copyright'))

  // The frontend: the packages its bundle holds, as its build listed them.
  for (const pkg of JSON.parse(fs.readFileSync(frontend, 'utf8'))) {
    add('frontend', pkg.name, pkg.version, pkg.license)
    const to = path.join(out, 'licences/frontend', `${pkg.name.replace('/', '+')}-${pkg.version}`)
    if (texts(pkg.dir, to) === 0) standard(`frontend ${pkg.name}`, pkg.license, to)
  }

  // Ubuntu's packages: those that own the files linuxdeploy and the GTK plugin gathered, each
  // with its copyright file. A file no package owns, and that the build does not make, fails it.
  const owners = dpkgOwners(host)
  const versions = dpkgVersions(host)
  const packages = new Map()
  for (const file of filesOf(appdir)) {
    if (OWN.has(file) || MADE.has(file) || file === HOOK || file.startsWith(`${OUT}/`)) continue
    if (/^usr\/share\/doc\/[^/]+\/copyright$/.test(file)) continue
    const owner = ownerOf(file, owners, (candidate) =>
      sameFile(path.join(appdir, file), path.join(host, candidate)),
    )
    if (!owner) {
      problems.push(`${file}: no package dpkg knows has this file`)
      continue
    }
    packages.set(owner, (packages.get(owner) ?? 0) + 1)
  }
  for (const pkg of [...packages.keys()].sort()) {
    let copyright
    try {
      copyright = fs.readFileSync(path.join(host, 'usr/share/doc', pkg, 'copyright'), 'utf8')
    } catch {
      problems.push(`${pkg}: no copyright file`)
      continue
    }
    const shipped = path.join(appdir, 'usr/share/doc', pkg, 'copyright')
    if (!fs.existsSync(shipped)) put(shipped, copyright)
    add('library', pkg, versions.get(pkg) ?? '', licencesIn(copyright))
  }

  // The tools whose output the image holds, at the versions the build container pins.
  const dockerfile = fs.readFileSync(path.join(checkout, 'container/Dockerfile'), 'utf8')
  const pinned = (name) => dockerfile.match(new RegExp(`^ARG ${name}=(\\S+)$`, 'm'))?.[1] ?? ''
  const notices = path.join(checkout, 'packaging/appimage/licences')
  add(
    'image',
    'AppImage runtime',
    pinned('APPIMAGE_RUNTIME_RELEASE'),
    'MIT, with musl, libfuse, squashfuse, libzstd and zlib linked in under their own terms',
  )
  // The runtime's own text, the texts of the libraries linked into it, and musl's.
  const runtime = path.join(out, 'licences/image/appimage-runtime')
  needed('AppImage runtime', path.join(notices, 'appimage-runtime/LICENSE'), path.join(runtime, 'LICENSE'))
  for (const name of fs.readdirSync(path.join(notices, 'appimage-runtime')))
    put(path.join(runtime, name), fs.readFileSync(path.join(notices, 'appimage-runtime', name)))
  needed('musl', musl, path.join(runtime, 'musl-copyright'))
  if (fs.existsSync(path.join(appdir, HOOK))) {
    add('image', 'linuxdeploy-plugin-gtk', pinned('GTK_PLUGIN_COMMIT').slice(0, 12), 'MIT')
    needed(
      'linuxdeploy-plugin-gtk',
      path.join(notices, 'linuxdeploy-plugin-gtk/LICENSE.txt'),
      path.join(out, 'licences/image/linuxdeploy-plugin-gtk/LICENSE.txt'),
    )
  }

  // The Runtime the full variant carries: Wine, as the manifest names the archive, with its
  // licence texts, kept for the version pinned, and where the source of that build is.
  let carried = []
  try {
    carried = fs.readdirSync(path.join(appdir, CARRIED))
  } catch {
    carried = []
  }
  const runtimes = runtimesOf(fs.readFileSync(path.join(checkout, MANIFEST), 'utf8'))
  const kept = path.join(notices, 'runtime')
  for (const file of carried) {
    const entry = runtimes.find((e) => e.url.split('/').pop() === file)
    if (!entry) {
      problems.push(`${CARRIED}/${file}: no Runtime of the manifest has this archive`)
      continue
    }
    const source = sourceOf(entry)
    if (!source) {
      problems.push(`${file}: a build of patched Wine, whose source this list cannot name`)
      continue
    }
    add(
      'runtime',
      'Wine',
      entry.wine,
      'LGPL-2.1-or-later, with the libraries its source bundles under their own terms',
      source,
    )
    const version = path.join(kept, 'wine-version')
    const keptFor = fs.existsSync(version) ? fs.readFileSync(version, 'utf8').trim() : ''
    if (keptFor !== entry.wine)
      problems.push(`Wine: the texts kept are Wine ${keptFor || '?'}'s, the image carries ${entry.wine}`)
    const to = path.join(out, 'licences/runtime', `wine-${entry.wine}`)
    for (const name of ['LICENSE', 'COPYING.LIB']) needed('Wine', path.join(kept, name), path.join(to, name))
    // The licence texts of the libraries Wine's source bundles (`libs/` of that release), which
    // its programs are built with.
    const libs = path.join(kept, 'libs')
    if (!fs.existsSync(libs)) problems.push(`Wine: no texts kept of the libraries its source bundles`)
    else for (const file of filesOf(libs)) put(path.join(to, 'libs', file), fs.readFileSync(path.join(libs, file)))
  }

  // ya-line's overlay of a Runtime (ADR 0009), which both variants carry: Wine's files built from
  // that release's source with ya-line's patches, under Wine's licence and with Wine's texts.
  let overlaid = []
  try {
    overlaid = fs.readdirSync(path.join(appdir, OVERLAY))
  } catch {
    overlaid = []
  }
  for (const id of overlaid) {
    const entry = runtimes.find((e) => e.id === id)
    if (!entry?.overlay_source) {
      problems.push(`${OVERLAY}/${id}: no Runtime of the manifest has this overlay`)
      continue
    }
    // Each Wine release's patches are its own, kept in a folder named for the release.
    const patchDir = `${PATCHES}/${entry.wine}`
    const patches = path.join(checkout, patchDir)
    if (!fs.existsSync(patches) || !fs.readdirSync(patches).some((f) => f.endsWith('.patch'))) {
      problems.push(`${id}: an overlay whose patches ya-line's source does not keep in ${patchDir}`)
      continue
    }
    // Named by the libraries it holds, `ntdll` for the first revision, `ntdll, dwrite` after it, and
    // by its revision, as a later one can hold the same libraries built with more patches.
    const revision = id.match(/-(ya-line\d+)$/)?.[1]
    const libraries = [
      ...new Set(
        filesOf(path.join(appdir, OVERLAY, id)).map((file) =>
          path.basename(file).replace(/\.(so|dll)$/, ''),
        ),
      ),
    ].sort((a, b) => (a === 'ntdll' ? -1 : b === 'ntdll' ? 1 : a.localeCompare(b)))
    add(
      'runtime',
      `Wine (${libraries.join(', ')}, patched by ya-line${revision ? `, ${revision}` : ''})`,
      entry.wine,
      'LGPL-2.1-or-later',
      `${entry.overlay_source}, with the patches in ${patchDir} of ya-line's source`,
    )
    const version = path.join(kept, 'wine-version')
    const keptFor = fs.existsSync(version) ? fs.readFileSync(version, 'utf8').trim() : ''
    if (keptFor !== entry.wine)
      problems.push(`Wine: the texts kept are Wine ${keptFor || '?'}'s, the overlay is ${entry.wine}'s`)
    const to = path.join(out, 'licences/runtime', `wine-${entry.wine}`)
    for (const name of ['LICENSE', 'COPYING.LIB']) needed('Wine', path.join(kept, name), path.join(to, name))
  }

  const required = GROUPS.filter(
    (group) => group !== 'runtime' || carried.length > 0 || overlaid.length > 0,
  )
  for (const group of required) {
    if (!listed.some((c) => c.group === group)) problems.push(`no component of ${group} is listed`)
  }
  const order = (c) => GROUPS.indexOf(c.group)
  listed.sort((a, b) => order(a) - order(b))
  const line = (c) =>
    [c.group, c.name, c.version, c.licence, ...(c.source ? [c.source] : [])].join('\t')
  put(path.join(out, 'components.tsv'), listed.map((c) => `${line(c)}\n`).join(''))
  return { problems, listed }
}

/** The manifest of the Runtimes ya-line can install, from the checkout. */
export const MANIFEST = 'crates/ya-line/src/runtime/manifest.toml'

/**
 * The Runtimes a manifest names, each with its identifier, Wine version and address, read line by
 * line as its layout has them: `key = value`, a `[[runtime]]` line before each Runtime's.
 */
export function runtimesOf(text) {
  const entries = []
  // A `[[runtime.overlay]]` line begins a file of the Runtime's overlay, whose fields are not the
  // Runtime's own.
  let inOverlay = false
  for (const raw of text.split('\n')) {
    const line = raw.trim()
    if (line === '[[runtime]]') {
      entries.push({})
      inOverlay = false
    } else if (line === '[[runtime.overlay]]') inOverlay = true
    else if (entries.length > 0 && !inOverlay && !line.startsWith('#') && line.includes('=')) {
      const [key, ...rest] = line.split('=')
      entries[entries.length - 1][key.trim()] = rest.join('=').trim().replace(/^"|"$/g, '')
    }
  }
  return entries.filter((e) => e.id && e.wine && e.url)
}

/**
 * Where the source of a Runtime's build is: Wine's release at WineHQ (a stable release, its
 * release candidates and its maintenance releases in the stable folder, development releases in
 * their series'), and where the archive was published, a release on GitHub by its page. Empty for
 * a build of patched Wine (Staging, TkG, Proton), whose source is not WineHQ's release alone.
 */
export function sourceOf(entry) {
  const file = entry.url.split('/').pop() ?? ''
  if (/staging|tkg|proton/i.test(`${entry.id} ${file}`)) return ''
  const [major, minor = ''] = entry.wine.split('.')
  // 11.0, 11.0.2 and 11.0-rc3 are the stable line's; 11.21 is a development release.
  const stable = /^0\b/.test(minor)
  const folder = stable ? `${major}.0` : `${major}.x`
  const wine = `https://dl.winehq.org/wine/source/${folder}/wine-${entry.wine}.tar.xz`
  const release = entry.url.match(
    /^(https:\/\/github\.com\/[^/]+\/[^/]+)\/releases\/download\/([^/]+)\//,
  )
  const build = release ? `built by ${release[1]}/releases/tag/${release[2]}` : `from ${entry.url}`
  return `${wine}, ${build}`
}

/**
 * The crates the program of the workspace member `root` is made of: those it reaches through
 * normal dependencies, the procedural macros left out with what only they reach.
 */
export function crates(metadata, root, problems) {
  const packages = new Map(metadata.packages.map((p) => [p.id, p]))
  const nodes = new Map(metadata.resolve.nodes.map((n) => [n.id, n]))
  const start = metadata.packages.find(
    (p) => p.name === root && metadata.workspace_members.includes(p.id),
  )
  if (!start) {
    problems.push(`${root} is no member of the workspace`)
    return []
  }
  const seen = new Set([start.id])
  const queue = [start.id]
  while (queue.length > 0) {
    for (const dep of nodes.get(queue.shift())?.deps ?? []) {
      if (seen.has(dep.pkg) || !dep.dep_kinds.some((kind) => kind.kind === null)) continue
      const pkg = packages.get(dep.pkg)
      if (pkg.targets.some((target) => target.kind.includes('proc-macro'))) continue
      seen.add(dep.pkg)
      queue.push(dep.pkg)
    }
  }
  return [...seen]
    .map((id) => packages.get(id))
    .sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version))
}

/** dpkg's record of which package installed which path, by file name. */
export function dpkgOwners(host) {
  const byName = new Map()
  const info = path.join(host, 'var/lib/dpkg/info')
  for (const file of fs.readdirSync(info)) {
    if (!file.endsWith('.list')) continue
    const pkg = file.slice(0, -'.list'.length).replace(/:[a-z0-9]+$/, '')
    for (const line of fs.readFileSync(path.join(info, file), 'utf8').split('\n')) {
      if (!line.startsWith('/')) continue
      const name = path.basename(line)
      if (!byName.has(name)) byName.set(name, [])
      byName.get(name).push({ pkg, path: line })
    }
  }
  return { byName }
}

/** The installed version of each package, from dpkg's status file. */
export function dpkgVersions(host) {
  const versions = new Map()
  const status = fs.readFileSync(path.join(host, 'var/lib/dpkg/status'), 'utf8')
  for (const stanza of status.split(/\n\n+/)) {
    const field = (name) => stanza.match(new RegExp(`^${name}: (.*)$`, 'm'))?.[1]
    if (field('Package') && field('Version') && /install ok installed/.test(field('Status') ?? ''))
      versions.set(field('Package'), field('Version'))
  }
  return versions
}

/**
 * The package that owns the AppDir's `file`: of the files dpkg installed under that name whose
 * content `confirm` says is the file's, the one at the same path, else, for a file linuxdeploy
 * moved (usr/lib/libz.so.1 from /lib/x86_64-linux-gnu/libz.so.1), the one with the most of its
 * path in common with it. None when no package or more than one fits.
 */
export function ownerOf(file, { byName }, confirm) {
  const candidates = (byName.get(path.basename(file)) ?? []).filter((c) => confirm(c.path))
  const same = new Set(candidates.filter((c) => c.path === `/${file}`).map((c) => c.pkg))
  if (same.size === 1) return [...same][0]
  const wanted = file.split('/').reverse()
  let best = []
  let bestLength = 0
  for (const candidate of candidates) {
    const parts = candidate.path.split('/').reverse()
    let length = 0
    while (length < wanted.length && parts[length] === wanted[length]) length += 1
    if (length > bestLength) {
      best = [candidate.pkg]
      bestLength = length
    } else if (length === bestLength) best.push(candidate.pkg)
  }
  const owners = new Set(best)
  return owners.size === 1 ? [...owners][0] : null
}

/**
 * Whether the AppDir's file at `copy` is the file at `original`: the same build ID for a program
 * or library that carries one, as linuxdeploy changes the library path a copy names but not that;
 * the same bytes for anything else.
 */
export function sameFile(copy, original) {
  let a
  let b
  try {
    a = fs.readFileSync(copy)
    b = fs.readFileSync(original)
  } catch {
    return false
  }
  const id = buildId(a)
  return id ? id === buildId(b) : a.equals(b)
}

/** The build ID an x86-64 ELF file carries (its GNU note), as hex; null for any other file. */
export function buildId(bytes) {
  if (bytes.length < 64 || bytes.readUInt32BE(0) !== 0x7f454c46 || bytes[4] !== 2 || bytes[5] !== 1)
    return null
  const phoff = Number(bytes.readBigUInt64LE(32))
  const size = bytes.readUInt16LE(54)
  const count = bytes.readUInt16LE(56)
  const align = (n) => (n + 3) & ~3
  for (let i = 0; i < count; i += 1) {
    const header = phoff + i * size
    if (header + 56 > bytes.length) return null
    if (bytes.readUInt32LE(header) !== 4) continue
    let at = Number(bytes.readBigUInt64LE(header + 8))
    const end = Math.min(at + Number(bytes.readBigUInt64LE(header + 32)), bytes.length)
    while (at + 12 <= end) {
      const nameSize = bytes.readUInt32LE(at)
      const descSize = bytes.readUInt32LE(at + 4)
      const type = bytes.readUInt32LE(at + 8)
      const desc = at + 12 + align(nameSize)
      if (type === 3 && nameSize === 4 && bytes.toString('latin1', at + 12, at + 15) === 'GNU')
        return desc + descSize <= bytes.length ? bytes.toString('hex', desc, desc + descSize) : null
      at = desc + align(descSize)
    }
  }
  return null
}

/** The licences an SPDX expression names, by identifier, its exceptions left out. */
export function licenceIds(expression) {
  return [
    ...new Set(
      expression
        .replace(/\s+WITH\s+[\w.+-]+/g, '')
        .split(/\s+(?:OR|AND)\s+|[()/,]/)
        .map((id) => id.trim())
        .filter(Boolean),
    ),
  ]
}

/**
 * The licences a copyright file names: the short names of a machine-readable one, in order, each
 * once, an expression of several taken apart into its names; for one in free form, a pointer to
 * it, which the AppDir carries.
 */
export function licencesIn(copyright) {
  if (!/^Format:/.test(copyright)) return 'see its copyright file'
  const names = []
  for (const match of copyright.matchAll(/^License:[ \t]*(\S.*)$/gm)) {
    for (const part of match[1].split(/,|\s+(?:and|or)\s+/)) {
      const name = part.trim().replace(/^(?:and|or)\s+/, '')
      if (name && !names.includes(name)) names.push(name)
    }
  }
  return names.length > 0 ? names.join(', ') : 'see its copyright file'
}

/** Every regular file under `dir`, by its path from there; links are not followed. */
export function filesOf(dir, prefix = '') {
  const found = []
  for (const entry of fs.readdirSync(path.join(dir, prefix), { withFileTypes: true })) {
    const relative = prefix ? `${prefix}/${entry.name}` : entry.name
    if (entry.isDirectory()) found.push(...filesOf(dir, relative))
    else if (entry.isFile()) found.push(relative)
  }
  return found.sort()
}

/** Writes `data` to `file`, readable by everyone, with the folders it needs. */
function put(file, data) {
  fs.mkdirSync(path.dirname(file), { recursive: true, mode: 0o755 })
  fs.writeFileSync(file, data)
  fs.chmodSync(file, 0o644)
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const [appdir, checkout, yaLineMetadata, windowMetadata, frontend] = process.argv.slice(2)
  if (!frontend) {
    console.error(
      'usage: components.mjs APPDIR CHECKOUT YA_LINE_METADATA WINDOW_METADATA FRONTEND_PACKAGES',
    )
    process.exit(2)
  }
  const host = process.env.YA_LINE_COMPONENTS_HOST || '/'
  const { problems, listed } = components({
    appdir,
    checkout,
    yaLineMetadata,
    windowMetadata,
    frontend,
    host,
  })
  for (const group of GROUPS) {
    console.log(`${group}: ${listed.filter((c) => c.group === group).length} components`)
  }
  if (problems.length > 0) {
    for (const problem of problems) console.error(`components: ${problem}`)
    process.exit(1)
  }
}
