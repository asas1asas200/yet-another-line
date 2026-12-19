import { reactive, watch } from 'vue'
import type { Adapter } from '../adapter/types'
import { errorOf, get, parseLine, type YaLineError, type YaLineRecord } from '../adapter/records'
import type { YaLineState } from './ya-line'

/**
 * What the window's buttons do; each has exactly one command behind it. `restart` restarts the
 * Supervisor alone (the notice of a Supervisor of another version); `restartApplication` ends the
 * application and starts it again (the notice of settings that wait for a restart).
 */
export type Activity = 'install' | 'start' | 'show' | 'stop' | 'restart' | 'restartApplication'

export const COMMANDS: Record<Activity, string[]> = {
  install: ['provision'],
  start: ['start'],
  show: ['show'],
  stop: ['stop'],
  restart: ['restart-supervisor'],
  restartApplication: ['restart'],
}

/**
 * How long a command that has ended stays under way while the status stream has not yet shown
 * its outcome; after that the window follows the stream as it is.
 */
export const SETTLE_MS = 10_000

/** Whether the status, as the stream reports it, shows what a command was waiting for. */
type Outcome = (status: Record<string, string>) => boolean

/** Whether the status shows the outcome of a command that succeeded. */
const OUTCOME: Record<Activity, Outcome> = {
  install: ({ state }) => state === 'stopped' || state === 'running',
  start: ({ state }) => state === 'running',
  show: () => true,
  stop: ({ state }) => state !== undefined && state !== 'running' && state !== 'unknown',
  restart: (status) => status['supervisor.current'] !== 'no',
  restartApplication: ({ state }) => state === 'running',
}

/**
 * Whether the status has caught up with a command that failed: an install or a start that failed
 * while it provisioned leaves the stream saying `provisioning` until its next look.
 */
const AFTER_FAILURE: Record<Activity, Outcome> = {
  install: ({ state }) => state !== 'provisioning',
  start: ({ state }) => state !== 'provisioning',
  show: () => true,
  stop: () => true,
  restart: () => true,
  restartApplication: () => true,
}

/** One Provisioning step as the last install or start reported it. */
export interface StepView {
  id: string
  /** `satisfied`, `needed`, `unknown`, `applying`, `applied` or `failed`. */
  state: string
}

/** The last progress record; `done` and `total` only when the record carried them. */
export interface ProgressView {
  step: string
  done?: number
  total?: number
}

/** A command that failed: its error record, or why there was none. */
export interface Failure {
  activity: Activity
  error: YaLineError | null
  /** The exit status when ya-line ran; null when it could not be run at all. */
  exitCode: number | null
}

export interface FlowState {
  /** The commands under way, each until the status shows its outcome. */
  busy: Record<Activity, boolean>
  /** The Provisioning steps the running or the last failed install or start reported. */
  steps: StepView[]
  /** The progress of the step under way, if any. */
  progress: ProgressView | null
  /** The level `ya-line stop` is trying now. */
  stopLevel: string | null
  /** The last command that failed, until another command runs. */
  failure: Failure | null
}

export interface Flow {
  state: FlowState
  /** Lets the flow run commands; until then, `run` does nothing. */
  attach(adapter: Adapter): void
  /** Runs the command behind an action, unless it is under way already. */
  run(activity: Activity): Promise<void>
}

function count(value: string | undefined): number | undefined {
  if (value === undefined || !/^\d+$/.test(value)) return undefined
  return Number(value)
}

/** The window's actions and what their commands report, beside the status `ya-line` follows. */
export function createFlow(yaLine: YaLineState): Flow {
  const state = reactive<FlowState>({
    busy: {
      install: false,
      start: false,
      show: false,
      stop: false,
      restart: false,
      restartApplication: false,
    },
    steps: [],
    progress: null,
    stopLevel: null,
    failure: null,
  })
  let adapter: Adapter | null = null
  /** Commands whose process runs now. */
  const running = new Set<Activity>()
  /** Commands that have ended and wait for the status to catch up, each until its outcome. */
  const settling = new Map<Activity, { until: Outcome; timer: ReturnType<typeof setTimeout> }>()
  /** Starts and shows a stop overtook: how they end is the stop's doing, not a failure. */
  const overtaken = new Set<Activity>()

  const finish = (activity: Activity): void => {
    clearTimeout(settling.get(activity)?.timer)
    settling.delete(activity)
    overtaken.delete(activity)
    state.busy[activity] = false
    if (activity === 'stop') state.stopLevel = null
    // A Provisioning that went through leaves nothing to show; a failed one stays in view.
    const provisions = activity === 'install' || activity === 'start'
    if (provisions && state.failure?.activity !== activity) {
      state.steps = []
      state.progress = null
    }
  }

  watch(
    () => yaLine.status,
    (now) => {
      for (const [activity, { until }] of [...settling]) {
        if (until(now)) finish(activity)
      }
    },
  )

  const apply = (record: YaLineRecord): void => {
    if (record.kind === 'step') {
      const id = get(record, 'id')
      const stepState = get(record, 'state')
      if (!id || !stepState) return
      const known = state.steps.find((step) => step.id === id)
      if (known) known.state = stepState
      else state.steps.push({ id, state: stepState })
      // Progress belongs to what came before this record, such as a wait before the step; the
      // step's own progress follows it.
      state.progress = null
    } else if (record.kind === 'progress') {
      const step = get(record, 'step')
      if (!step) return
      state.progress = {
        step,
        done: count(get(record, 'done')),
        total: count(get(record, 'total')),
      }
    } else if (record.kind === 'stop' && get(record, 'state') === 'trying') {
      state.stopLevel = get(record, 'level') ?? null
    }
  }

  const run = async (activity: Activity): Promise<void> => {
    if (!adapter || running.has(activity)) return
    // A command that only waits for the status to catch up may run again, as a retry does.
    clearTimeout(settling.get(activity)?.timer)
    settling.delete(activity)
    running.add(activity)
    state.busy[activity] = true
    state.failure = null
    if (activity === 'install' || activity === 'start') {
      state.steps = []
      state.progress = null
    }
    if (activity === 'stop') {
      state.stopLevel = null
      if (state.busy.start) overtaken.add('start')
      if (state.busy.show) overtaken.add('show')
    }
    let error: YaLineError | null = null
    let exitCode: number | null = null
    try {
      exitCode = await adapter.run(COMMANDS[activity], (line) => {
        const parsed = parseLine(line)
        if (parsed.type !== 'record') return
        error = errorOf(parsed.record) ?? error
        apply(parsed.record)
      })
    } catch {
      // ya-line could not be run: no records, no exit status.
    }
    running.delete(activity)
    if (overtaken.has(activity)) {
      finish(activity)
      return
    }
    const failed = error !== null || exitCode !== 0
    if (failed) state.failure = { activity, error, exitCode }
    const until = failed ? AFTER_FAILURE[activity] : OUTCOME[activity]
    if (until(yaLine.status)) {
      finish(activity)
    } else {
      settling.set(activity, { until, timer: setTimeout(() => finish(activity), SETTLE_MS) })
    }
  }

  return {
    state,
    attach(next) {
      adapter = next
    },
    run,
  }
}
