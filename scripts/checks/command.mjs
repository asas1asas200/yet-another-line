// Runs one command of the check: in a process group of its own, with a log of its own, and with a
// time limit, past which it is ended.

import { spawn } from 'node:child_process'
import fs from 'node:fs'
import path from 'node:path'

/** How long a command that was told to end has for it, in seconds, before it is killed. */
const GRACE = 20

/** What ends each command that runs now. */
const running = new Set()

/**
 * Runs `argv` and resolves once it ended, to whether it `passed`, how many `seconds` it took, its
 * `log`, and whether it `outran` its limit. What it prints is added to the file `log`; with `out`,
 * its standard output goes to that file instead. Past `limit` seconds it is ended, with every
 * process of its group, and a last line of the log says so. `nice` has it give way to what is not
 * nice: a lint, which waits for nothing, runs beside tests that do.
 */
export function run(argv, { cwd, env = process.env, log, out, limit, nice = 0, grace = GRACE }) {
  const [program, ...args] = nice > 0 ? ['nice', '-n', String(nice), ...argv] : argv
  const opened = [log, out ?? log].map((file) => {
    fs.mkdirSync(path.dirname(file), { recursive: true })
    return fs.openSync(file, 'a')
  })
  const note = (line) => fs.appendFileSync(log, `\n${line}\n`)
  const began = performance.now()
  return new Promise((resolve) => {
    const child = spawn(program, args, {
      cwd,
      env,
      detached: true,
      stdio: ['ignore', opened[1], opened[0]],
    })
    for (const file of opened) fs.closeSync(file)
    let outran = false
    let killing
    const end = () => {
      signal(child, 'SIGTERM')
      killing ??= setTimeout(() => signal(child, 'SIGKILL'), grace * 1000)
    }
    running.add(end)
    const limiting = setTimeout(() => {
      outran = true
      end()
    }, limit * 1000)
    const ended = (code) => {
      clearTimeout(limiting)
      clearTimeout(killing)
      running.delete(end)
      const seconds = (performance.now() - began) / 1000
      resolve({ passed: code === 0 && !outran, outran, seconds, log })
    }
    child.on('error', (error) => {
      note(`${program} does not start: ${error.message}`)
      ended()
    })
    child.on('exit', (code, name) => {
      if (outran) note(`It did not end within its limit of ${limit} s, and was ended.`)
      else if (name) note(`It was ended by ${name}.`)
      ended(code)
    })
  })
}

/** Ends every command that runs, as an interrupt asks. */
export function endAll() {
  for (const end of running) end()
}

/** Sends `name` to the process group of `child`, which may be gone. */
function signal(child, name) {
  try {
    process.kill(-child.pid, name)
  } catch {
    // It ended meanwhile.
  }
}
