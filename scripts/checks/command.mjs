// Runs one command of the check: in a session of its own, with a log of its own, and with a time
// limit, past which it is ended.

import { spawn } from 'node:child_process'
import fs from 'node:fs'
import path from 'node:path'

/** How long a command that was told to end has for it, in seconds, before it is killed. */
const GRACE = 20

/**
 * Runs its arguments with the nice value `$0`. Where Linux shares the processors out among sessions
 * first, as it does on most desktops (autogroup, sched(7)), that counts only among the processes of
 * one session, and each command here has its own: so the session gets the value too. The kernel
 * takes such a value once in a tenth of a second, whoever gives it.
 */
const GIVE_WAY = `
for _ in 1 2 3 4 5; do
  [ -w /proc/self/autogroup ] || break
  echo "$0" > /proc/self/autogroup && break
  sleep 0.2
done 2> /dev/null
exec nice -n "$0" "$@"`

/** What ends each command that runs now. */
const running = new Set()

/**
 * Runs `argv` and resolves once it ended, to whether it `passed`, how many `seconds` it took, its
 * `log`, and whether it `outran` its limit. What it prints is added to the file `log`; with `out`,
 * its standard output goes to that file instead. Past `limit` seconds it is ended, with every
 * process it started, and a last line of the log says so. `nice` has it give way to what is not
 * nice: a lint, which waits for nothing, runs beside tests that do.
 */
export function run(argv, { cwd, env = process.env, log, out, limit, nice = 0, grace = GRACE }) {
  const [program, ...args] = nice > 0 ? ['sh', '-c', GIVE_WAY, String(nice), ...argv] : argv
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
      const groups = groupsOf(child.pid)
      signal(groups, 'SIGTERM')
      killing ??= setTimeout(() => signal(groups, 'SIGKILL'), grace * 1000)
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

/**
 * The process groups of `pid` and of every process it started, and those started, as Linux knows
 * them now: Playwright, for one, has the server of the browser tests in a group of its own.
 */
function groupsOf(pid) {
  const children = new Map()
  const group = new Map([[pid, pid]])
  for (const entry of fs.readdirSync('/proc').filter((name) => /^\d+$/.test(name))) {
    let stat
    try {
      stat = fs.readFileSync(`/proc/${entry}/stat`, 'utf8')
    } catch {
      continue // It ended meanwhile.
    }
    // The name, in brackets, may hold anything; after it come the state, the parent and the group.
    const [, parent, its] = stat
      .slice(stat.lastIndexOf(')') + 2)
      .split(' ')
      .map(Number)
    children.set(parent, [...(children.get(parent) ?? []), Number(entry)])
    group.set(Number(entry), its)
  }
  const tree = [pid]
  for (const one of tree) tree.push(...(children.get(one) ?? []))
  return new Set(tree.map((one) => group.get(one)))
}

/** Sends `name` to each process group of `groups`, which may be gone. */
function signal(groups, name) {
  for (const group of groups) {
    try {
      process.kill(-group, name)
    } catch {
      // It ended meanwhile.
    }
  }
}
