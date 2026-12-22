// Runs the parts of the check side by side: each once the parts it waits for passed.

/**
 * Runs `parts`, in their order, at most `most` at once, and resolves to each one's result by its
 * name. A part is `{ name, after, run }`: `after` names the parts before it that it waits for, and
 * `run` resolves to its result, whose `passed` says how it went. One that `pools` runs work of its
 * own side by side, as the machine has room, and takes no other's place. A part that fails keeps
 * only those that wait for it from running, whose result names it in `waited`; every other runs on,
 * so that one run names all that fails. No part starts once `stopped` says that an interrupt came.
 * `told` hears of each result as it comes.
 */
export async function runParts(parts, { most, stopped = () => false, told = () => {} }) {
  const known = new Set()
  for (const { name, after = [] } of parts) {
    const unknown = after.find((wanted) => !known.has(wanted))
    if (unknown) throw new Error(`"${name}" waits for "${unknown}", which is no part before it`)
    if (known.has(name)) throw new Error(`two parts are named "${name}"`)
    known.add(name)
  }
  const results = new Map()
  const running = new Map()
  const full = () => [...running.keys()].filter((part) => !part.pools).length >= most
  const settle = (part, result) => {
    results.set(part.name, result)
    told(part, result)
  }
  let waiting = [...parts]
  while (waiting.length > 0 || running.size > 0) {
    const later = []
    for (const part of waiting) {
      const after = part.after ?? []
      const failed = after.find((name) => results.has(name) && !results.get(name).passed)
      if (stopped()) settle(part, { passed: false, waited: 'an interrupt' })
      else if (failed) settle(part, { passed: false, waited: failed })
      else if (!after.every((name) => results.has(name)) || (!part.pools && full()))
        later.push(part)
      else running.set(part, start(part))
    }
    waiting = later
    if (running.size > 0) await Promise.race(running.values())
  }
  return results

  async function start(part) {
    let result
    try {
      result = await part.run()
    } catch (error) {
      result = { passed: false, said: error.stack }
    }
    running.delete(part)
    settle(part, result)
  }
}

/**
 * Which of `parts` a run takes, in their order, each waiting only for parts taken: those `wanted`
 * says, and, of the others, those that a part taken waits for, but none that `done` says is done. A
 * part that only makes ready for others (`prepares`) is never wanted for itself.
 */
export function taken(parts, { wanted, done }) {
  const needed = new Set()
  const names = new Set()
  for (const { name, prepares, after = [] } of parts.toReversed()) {
    if (done(name) || !(needed.has(name) || (!prepares && wanted(name)))) continue
    names.add(name)
    for (const other of after) needed.add(other)
  }
  return parts
    .filter((part) => names.has(part.name))
    .map((part) => ({ ...part, after: (part.after ?? []).filter((name) => names.has(name)) }))
}
