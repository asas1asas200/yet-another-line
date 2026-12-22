// What the check keeps between its runs, in Cargo's target directory: which parts passed on which
// files, so that the quick check runs a part again only when something it reads changed, and how
// long each test took, so that the longest start first (docs/checks.md).

import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import fs from 'node:fs'
import path from 'node:path'

/** On how many states of the files it reads a part's pass is kept, for who goes back to one. */
const PASSES = 8

/** The files of a checkout: every one git tracks, and every new one it does not ignore. */
export class Checkout {
  constructor(root) {
    this.root = root
    const listed = execFileSync(
      'git',
      ['ls-files', '-z', '--cached', '--others', '--exclude-standard'],
      { cwd: root, encoding: 'utf8', maxBuffer: 2 ** 28 },
    )
    this.paths = [...new Set(listed.split('\0').filter(Boolean))].sort()
    this.sums = new Map()
  }

  /**
   * The digest of the files `reads` names: `reads.of` holds path prefixes, and `reads.not` those
   * left out again; of the prefixes that a path begins with, the longest decides.
   */
  digest(reads) {
    const sum = createHash('sha256')
    for (const file of this.paths.filter((path) => isRead(path, reads))) {
      sum.update(`${file}\0${this.#sum(file)}\0`)
    }
    return sum.digest('hex')
  }

  /** When the newest of the files `reads` names was written, in milliseconds. */
  newest(reads) {
    const read = this.paths.filter((path) => isRead(path, reads))
    const stats = read.map((file) =>
      fs.lstatSync(path.join(this.root, file), { throwIfNoEntry: false }),
    )
    return Math.max(0, ...stats.map((stat) => stat?.mtimeMs ?? 0))
  }

  #sum(file) {
    let sum = this.sums.get(file)
    if (!sum) {
      const place = path.join(this.root, file)
      const stat = fs.lstatSync(place, { throwIfNoEntry: false })
      // A file git tracks may be gone, a link and a program are told from a plain file.
      if (!stat) sum = 'gone'
      else if (stat.isSymbolicLink()) sum = `link ${fs.readlinkSync(place)}`
      else if (!stat.isFile()) sum = 'no file'
      else {
        const content = createHash('sha256').update(fs.readFileSync(place)).digest('hex')
        sum = `${stat.mode & 0o111 ? 'program' : 'file'} ${content}`
      }
      this.sums.set(file, sum)
    }
    return sum
  }
}

/** Whether a part that `reads` such prefixes reads `file`. */
export function isRead(file, { of, not = [] }) {
  const longest = (prefixes) =>
    Math.max(-1, ...prefixes.filter((prefix) => file.startsWith(prefix)).map((p) => p.length))
  return longest(of) > longest(not)
}

/** A JSON file of what is kept, written whole or not at all; one that does not read is empty. */
export class Kept {
  constructor(file) {
    this.file = file
    try {
      this.entries = JSON.parse(fs.readFileSync(file, 'utf8'))
    } catch {
      this.entries = {}
    }
  }

  write(entries) {
    this.entries = { ...this.entries, ...entries }
    fs.mkdirSync(path.dirname(this.file), { recursive: true })
    const draft = `${this.file}.${process.pid}`
    fs.writeFileSync(draft, `${JSON.stringify(this.entries, null, 1)}\n`)
    fs.renameSync(draft, this.file)
  }
}

/**
 * Which of `parts`, the quick check's, passed on which files, kept in `file`: what passed passes
 * again as long as the files it reads (`reads`), what it does and the `tools` that run it are the
 * same. A share of a part's work that reads less (`share`) has passes of its own.
 */
export class Passes {
  constructor(file, { parts, tools, root = '.' }) {
    this.kept = new Kept(file)
    this.parts = parts.filter((part) => part.reads)
    this.tools = tools
    this.root = root
    this.digests = this.#digests()
  }

  /**
   * The parts that passed before on the files as they are, and whose work is in place, each with
   * when; and of one that did not, its share that did.
   */
  before() {
    const checkout = new Checkout(this.root)
    const known = (name) => this.#of(name).find((pass) => pass.digest === this.digests.get(name))
    const inPlace = ({ name, makes = [], reads }) => {
      if (makes.length === 0) return true
      // Of its last pass, all of it there, and none older than what it was made from.
      const made = makes
        .map((file) => fs.statSync(path.join(this.root, file), { throwIfNoEntry: false }))
        .map((stat) => stat?.mtimeMs ?? 0)
      return known(name) === this.#of(name)[0] && Math.min(...made) >= checkout.newest(reads)
    }
    const before = new Map()
    for (const part of this.parts) {
      const { name, share } = part
      if (known(name) && inPlace(part)) before.set(name, known(name).at)
      else if (share && known(share.name)) before.set(share.name, known(share.name).at)
    }
    return before
  }

  /**
   * Keeps which parts passed, by their `results`, and their shares, on the files as they were when
   * this was made and still are. What the run left out, as passed `before`, stays as it was.
   */
  keep(results, before) {
    const at = `${new Date().toISOString().slice(0, 16).replace('T', ' ')} UTC`
    const now = this.#digests()
    const passed = this.parts
      .filter(({ name }) => results.get(name)?.passed)
      .flatMap(({ name, share }) => [name, ...(share ? [share.name] : [])])
      .filter((name) => !before.has(name) && now.get(name) === this.digests.get(name))
    const passes = (name) => {
      const digest = now.get(name)
      const others = this.#of(name).filter((pass) => pass.digest !== digest)
      return [{ digest, at }, ...others].slice(0, PASSES)
    }
    this.kept.write(Object.fromEntries(passed.map((name) => [name, passes(name)])))
  }

  /** The passes kept of `name`, the last first: the digest of the files, and when. */
  #of(name) {
    return [this.kept.entries[name] ?? []].flat()
  }

  /** The digest of what each part, and each share, reads and does, by its name. */
  #digests() {
    const checkout = new Checkout(this.root)
    const digest = ({ reads, commands, does, env }) => {
      const text = JSON.stringify([checkout.digest(reads), commands, String(does), env, this.tools])
      return createHash('sha256').update(text).digest('hex')
    }
    const all = this.parts.flatMap((part) => [
      part,
      ...(part.share ? [{ ...part, ...part.share }] : []),
    ])
    return new Map(all.map((part) => [part.name, digest(part)]))
  }
}
