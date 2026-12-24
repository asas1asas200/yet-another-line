// Runs one command of the check: in a session of its own, with a log of its own, and with a time
// limit, past which it is ended.

import { spawn } from 'node:child_process'
import fs from 'node:fs'
import path from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'

/** How long a command that was told to end has for it, in seconds, before it is killed. */
const GRACE = 20
/** How long one that was killed is waited for: one that waits for a device may not go at once. */
const KILLED = 5

/**
 * Runs its arguments with the nice value `$0`. Where Linux shares the processors out among sessions
 * first, as it does on most desktops (autogroup, sched(7)), that counts only among the processes of
 * one session, and each command here has its own: so the session gets the value too. The kernel
 * takes such a value once in a tenth of a second, whoever gives it, and a check starts a dozen of
 * these at once: each asks for some seconds before it goes without.
 */
const GIVE_WAY = `
asked=0
while [ "$asked" -lt 50 ] && [ -w /proc/self/autogroup ]; do
  echo "$0" > /proc/self/autogroup && break
  asked=$((asked + 1))
  sleep 0.1
done 2> /dev/null
exec nice -n "$0" "$@"`

/** What ends each command that runs now. */
const running = new Set()

/**
 * Runs `argv` and resolves once it ended, to whether it `passed`, how many `seconds` it took, its
 * `log`, and whether it `outran` its limit. What it prints is added to the file `log`; with `out`,
 * its standard output goes to that file instead. Past `limit` seconds it is ended, with every
 * process it started, and a last line of the log says so; what has not ended `grace` seconds after
 * it was told to is killed, whichever of them it is. `nice` has it give way to what is not nice: a
 * lint, which waits for nothing, runs beside tests that do.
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
    // Once it was told to end: every process group it had then, and when what is left is killed.
    let told
    const end = () => {
      told ??= { groups: new Set(), at: performance.now() + grace * 1000 }
      for (const group of groupsOf(child.pid)) told.groups.add(group)
      signal(told.groups, 'SIGTERM')
      told.killing ??= setTimeout(() => signal(told.groups, 'SIGKILL'), grace * 1000)
    }
    running.add(end)
    const limiting = setTimeout(() => {
      outran = true
      end()
    }, limit * 1000)
    const ended = async (code) => {
      clearTimeout(limiting)
      if (told) await gone(told)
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

/**
 * Resolves once every process of `groups`, which were told to end, did: those that do not are killed
 * `at` their time (`killing`), though the command itself ended before. A program that a test left
 * running would load the machine, and hold its files, long after the check.
 */
async function gone({ groups, at, killing }) {
  const living = () =>
    processes().some(({ state, group }) => groups.has(group) && !/[ZX]/.test(state))
  while (living() && performance.now() < at + KILLED * 1000) await sleep(100)
  clearTimeout(killing)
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
  const all = processes()
  const groups = new Set([pid])
  const tree = [pid]
  for (const one of tree) {
    for (const child of all.filter(({ parent }) => parent === one)) {
      tree.push(child.pid)
      groups.add(child.group)
    }
  }
  return groups
}

/** The processes there are, as Linux knows them now. */
function processes() {
  const all = []
  for (const entry of fs.readdirSync('/proc').filter((name) => /^\d+$/.test(name))) {
    let stat
    try {
      stat = fs.readFileSync(`/proc/${entry}/stat`, 'utf8')
    } catch {
      continue // It ended meanwhile.
    }
    // The name, in brackets, may hold anything; after it come the state, the parent and the group.
    const [state, parent, group] = stat.slice(stat.lastIndexOf(')') + 2).split(' ')
    all.push({ pid: Number(entry), state, parent: Number(parent), group: Number(group) })
  }
  return all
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
