// What the check keeps between its runs, in Cargo's target directory: which parts passed on which
// files, so that the quick check runs a part again only when something it reads changed, and how
// long each test took, so that the longest start first (docs/checks.md).

import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import fs from 'node:fs'
import path from 'node:path'

/** On how many states of the files it reads a part's pass is kept, for who goes back to one. */
const PASSES = 8

/**
 * The files of a checkout as they are when this is made: every one git tracks, and every new one it
 * does not ignore.
 */
export class Checkout {
  constructor(root) {
    this.root = root
    const listed = execFileSync(
      'git',
      ['ls-files', '-z', '--cached', '--others', '--exclude-standard'],
      { cwd: root, encoding: 'utf8', maxBuffer: 2 ** 28 },
    )
    this.paths = [...new Set(listed.split('\0').filter(Boolean))].sort()
    // Before any is read, so that what changes from here on is told by them. A file git tracks may be
    // gone.
    this.stats = new Map(
      this.paths.map((file) => [
        file,
        fs.lstatSync(path.join(root, file), { throwIfNoEntry: false }),
      ]),
    )
    this.sums = new Map()
  }

  /**
   * The digest of the files `reads` names: `reads.of` holds path prefixes, and `reads.not` those
   * left out again; of the prefixes that a path begins with, the longest decides.
   */
  digest(reads) {
    const sum = createHash('sha256')
    for (const file of this.#read(reads)) sum.update(`${file}\0${this.#sum(file)}\0`)
    return sum.digest('hex')
  }

  /** When the newest of the files `reads` names was written, in milliseconds. */
  newest(reads) {
    return Math.max(0, ...this.#read(reads).map((file) => this.stats.get(file)?.mtimeMs ?? 0))
  }

  /**
   * Whether the files `reads` names were left alone from here to `later`, another of the same
   * checkout: one written meanwhile, and written back as it was, was not, as who read it in between
   * read something else. A file that came and went again goes unseen.
   */
  untouched(reads, later) {
    const [then, now] = [this.#read(reads), later.#read(reads)]
    const changed = (checkout, file) => checkout.stats.get(file)?.ctimeMs
    return (
      then.length === now.length &&
      then.every((file, at) => file === now[at] && changed(this, file) === changed(later, file))
    )
  }

  #read(reads) {
    return this.paths.filter((file) => isRead(file, reads))
  }

  #sum(file) {
    let sum = this.sums.get(file)
    if (!sum) {
      const place = path.join(this.root, file)
      const stat = this.stats.get(file)
      // A link and a program are told from a plain file.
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
    this.checkout = new Checkout(root)
    this.digests = this.#digests(this.checkout)
  }

  /**
   * The parts that passed before on the files as they are, and whose work is in place, each with
   * when; and of one that did not, its share that did.
   */
  before() {
    const known = (name) => this.#of(name).find((pass) => pass.digest === this.digests.get(name))
    const inPlace = ({ name, makes = [], reads }) => {
      if (makes.length === 0) return true
      // Of its last pass, all of it there, and none older than what it was made from.
      const made = makes
        .map((file) => fs.statSync(path.join(this.root, file), { throwIfNoEntry: false }))
        .map((stat) => stat?.mtimeMs ?? 0)
      return known(name) === this.#of(name)[0] && Math.min(...made) >= this.checkout.newest(reads)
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
   * Forgets the passes of the part `name`, if it makes something, as it begins to: what is in place
   * from then on is of its last run alone, on whatever files, and of none before it has passed.
   */
  begins(name) {
    if (this.parts.some((part) => part.name === name && part.makes)) this.kept.write({ [name]: [] })
  }

  /**
   * Keeps how the parts went, by their `results`. One that passed, and its share, did so on the files
   * as they were when this was made, unless one of them was touched since; one that passed in
   * part (`some`) shows nothing of the rest. One that failed has passed on those files no longer,
   * nor on those there are now, whatever run found it so. What did not run (`none`), or not to its
   * end (`waited`), stays as it was, and so does what the run left out as passed `before`.
   */
  keep(results, before) {
    const at = `${new Date().toISOString().slice(0, 16).replace('T', ' ')} UTC`
    const now = new Checkout(this.root)
    const digests = this.#digests(now)
    const kept = {}
    for (const { name, reads, makes, share } of this.parts) {
      const { passed, some, none, waited } = results.get(name) ?? { none: true }
      if (none || waited) continue
      const all = [{ name, reads }, ...(share && !before.has(share.name) ? [share] : [])]
      for (const one of all) {
        const digest = this.digests.get(one.name)
        const others = (...of) => this.#of(one.name).filter((pass) => !of.includes(pass.digest))
        if (!passed) kept[one.name] = others(digest, digests.get(one.name))
        else if (!some && this.checkout.untouched(one.reads, now))
          kept[one.name] = [{ digest, at }, ...others(digest)].slice(0, makes ? 1 : PASSES)
      }
    }
    this.kept.write(kept)
  }

  /** The passes kept of `name`, the last first: the digest of the files, and when. */
  #of(name) {
    return [this.kept.entries[name] ?? []].flat()
  }

  /** The digest of what each part, and each share, reads in `checkout` and does, by its name. */
  #digests(checkout) {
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
