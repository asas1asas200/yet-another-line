import { reactive } from 'vue'
import type { Adapter } from '../adapter/types'
import { StatusView, errorOf, get, parseLine, type YaLineError } from '../adapter/records'

/** How long the window waits before following the status again after the stream ended. */
export const RESUBSCRIBE_MS = 2000

/** What the window knows about ya-line, derived only from the records `ya-line` reported. */
export interface YaLineState {
  /** True until the first status record arrives. */
  loading: boolean
  /** Status keys as merged from the stream; empty while unknown. */
  status: Record<string, string>
  /** The failure the status stream reported, if any. */
  error: YaLineError | null
  /** The failure of the last command the window ran, if any; it stays until replaced. */
  failure: YaLineError | null
  /** The ya-line command itself could not be run. */
  unavailable: boolean
  /** The status stream ended by itself; what was shown is no longer known to be true. */
  lost: boolean
}

export function createYaLineState(): YaLineState {
  return reactive({
    loading: true,
    status: {},
    error: null,
    failure: null,
    unavailable: false,
    lost: false,
  })
}

/**
 * Follows the status stream and keeps `state` up to date. When the stream ends by itself the
 * state becomes unknown and the window follows it again after a pause. Returns a function that
 * stops following.
 */
export async function followStatus(adapter: Adapter, state: YaLineState): Promise<() => void> {
  let stopped = false
  let unsubscribe: () => void = () => {}
  const subscribe = async (): Promise<void> => {
    const view = new StatusView()
    try {
      unsubscribe = await adapter.subscribeStatus(
        (line) => {
          const parsed = parseLine(line)
          if (parsed.type !== 'record') return
          const failure = errorOf(parsed.record)
          if (failure) {
            state.error = failure
            state.loading = false
            return
          }
          if (view.apply(parsed.record)) {
            state.status = Object.fromEntries(view.values)
            state.error = null
            state.lost = false
            state.loading = false
          }
        },
        () => {
          if (stopped) return
          state.status = {}
          state.lost = true
          state.loading = false
          setTimeout(() => {
            if (!stopped) void subscribe()
          }, RESUBSCRIBE_MS)
        },
      )
    } catch {
      state.unavailable = true
      state.loading = false
    }
  }
  await subscribe()
  return () => {
    stopped = true
    unsubscribe()
  }
}

/** The result of one command: its records' failure, if any, and its exit status. */
export interface CommandResult {
  exitCode: number
  error: YaLineError | null
}

/** Runs one command, passing each record to `onRecord`; reports the failure it emitted. */
export async function runCommand(
  adapter: Adapter,
  args: string[],
  onRecord: (record: import('../adapter/records').YaLineRecord) => void = () => {},
  onText: (text: string) => void = () => {},
): Promise<CommandResult> {
  let error: YaLineError | null = null
  const exitCode = await adapter.run(args, (line) => {
    const parsed = parseLine(line)
    if (parsed.type !== 'record') {
      onText(parsed.text)
      return
    }
    error = errorOf(parsed.record) ?? error
    onRecord(parsed.record)
  })
  return { exitCode, error }
}

/** Reads one setting through `ya-line config get`. */
export async function readSetting(
  adapter: Adapter,
  key: string,
): Promise<{ value?: string; error: YaLineError | null }> {
  let value: string | undefined
  const result = await runCommand(adapter, ['config', 'get', key], (record) => {
    if (record.kind === 'config' && get(record, 'key') === key) value = get(record, 'value')
  })
  return { value, error: result.error }
}
