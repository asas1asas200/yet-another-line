// What the check keeps between its runs, in Cargo's target directory: which parts passed on which
// files, so that the quick check runs a part again only when something it reads changed, and how
// long each test took, so that the longest start first (docs/checks.md).

import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import fs from 'node:fs'
import path from 'node:path'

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
