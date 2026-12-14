/**
 * The adapter between the Launcher window and the `yal` command. It has two operations and no
 * product logic: everything the window shows comes from the records `yal` reports.
 */
export interface Adapter {
  /**
   * Runs `yal` with the given arguments and calls `onLine` for each line of its standard output
   * as it arrives. Resolves to the exit status once every line has been delivered.
   */
  run(args: string[], onLine: (line: string) => void): Promise<number>

  /**
   * Starts the status stream (`yal status --watch`) and calls `onLine` for each line, then
   * `onEnd` if the stream ends by itself. Resolves to a function that ends the subscription.
   */
  subscribeStatus(onLine: (line: string) => void, onEnd: () => void): Promise<() => void>
}

/** What the Rust side sends over a channel: a line of output, or the end of the output. */
export type StreamMessage = { line: string } | { exit: number | null }
