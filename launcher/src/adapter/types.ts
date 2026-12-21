/** The words of a save dialog, in the window's language. */
export interface SaveLabels {
  /** The dialog's title. */
  title: string
  /** Its button that saves. */
  accept: string
  /** Its button that cancels. */
  cancel: string
  /** The file name it offers. */
  name: string
}

/**
 * The adapter between the Launcher window and the `ya-line` command. It runs `ya-line` and has no
 * product logic: everything the window shows comes from the records `ya-line` reports. Besides, it
 * reaches the two things of the Host's desktop a page cannot, its clipboard and its file chooser,
 * and ends the window.
 */
export interface Adapter {
  /**
   * Runs `ya-line` with the given arguments and calls `onLine` for each line of its standard output
   * as it arrives. Resolves to the exit status once every line has been delivered.
   */
  run(args: string[], onLine: (line: string) => void): Promise<number>

  /**
   * Starts the status stream (`ya-line status --watch`) and calls `onLine` for each line, then
   * `onEnd` if the stream ends by itself. Resolves to a function that ends the subscription.
   */
  subscribeStatus(onLine: (line: string) => void, onEnd: () => void): Promise<() => void>

  /** Puts `text` on the desktop's clipboard. */
  copyText(text: string): Promise<void>

  /**
   * Asks where to save `text`, with the desktop's file chooser in these words, and writes it there.
   * Resolves to true once it is written, false when the user cancelled; rejects when it could not
   * be written.
   */
  saveText(text: string, labels: SaveLabels): Promise<boolean>

  /**
   * Closes the window and ends its program, as after an update, once the window of the new version
   * was opened (`ya-line update relaunch`).
   */
  quit(): Promise<void>
}

/** What the Rust side sends over a channel: a line of output, or the end of the output. */
export type StreamMessage = { line: string } | { exit: number | null }
