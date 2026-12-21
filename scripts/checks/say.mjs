// What the check prints as it goes (docs/checks.md).

import fs from 'node:fs'
import path from 'node:path'

/** How many lines of a failure's log are printed; the rest is in its file. */
const SHOWN = 300

/** Prints a line with how long the check has been going. */
export function say(text) {
  console.log(`[${(performance.now() / 1000).toFixed(0).padStart(4)} s] ${text}`)
}

export function duration(seconds) {
  return `${seconds < 100 ? seconds.toFixed(1) : seconds.toFixed(0)} s`
}

export function count(many, one, more = `${one}s`) {
  return `${many} ${many === 1 ? one : more}`
}

/** Where a log is, as a person reads it from the checkout's root. */
export function placeOf(log) {
  return path.relative('.', log)
}

/** Where a log is and what it holds: its end, when it is long. */
export function shown(log) {
  const lines = fs.readFileSync(log, 'utf8').trimEnd().split('\n')
  const what =
    lines.length > SHOWN ? `the last ${SHOWN} of the ${lines.length} lines of its log` : 'its log'
  return `${what}, ${placeOf(log)}:\n${lines.slice(-SHOWN).join('\n')}\n`
}
