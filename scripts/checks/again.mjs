// Runs the tests that failed beside others once more, alone (docs/checks.md, Tests that fail under
// load): those of scripts/check --again and of a desktop's suites (desktop.mjs --again).

import fs from 'node:fs'

import { duration, placeOf, say } from './say.mjs'

/** More failures than this in one run are no matter of load: none of them runs again alone. */
const MOST = 10

/**
 * Runs each of the `failed` tests once more, alone, by its `run`: one that passes then failed for
 * the load of the others beside it, which is said, with both its logs, and never passed over.
 */
export async function runAgain(failed, stopped) {
  if (failed.length > MOST) return []
  const again = []
  for (const { id, run, log, outran } of failed) {
    if (stopped()) break
    const loaded = log.replace(/\.log$/, '.under-load.log')
    fs.renameSync(log, loaded)
    say(`runs again, alone: ${id}`)
    const { passed, seconds } = await run()
    if (stopped()) break
    const under = outran ? 'ended at its time limit' : 'failed'
    const said =
      `${id} ${under} under load, ${passed ? 'passed' : 'failed'} alone, in ${duration(seconds)}; ` +
      `its log under load ${placeOf(loaded)}, alone ${placeOf(log)}`
    again.push({ id, passed, said })
  }
  return again
}

/** Tells of the tests that ran again, in the words the release check reads in a part's log. */
export function tell(again) {
  if (again.length === 0) return
  console.log('\nFailed beside others, and run again alone:')
  for (const one of again) console.log(`Ran again: ${one.said}`)
}
