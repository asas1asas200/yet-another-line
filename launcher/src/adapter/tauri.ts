import { Channel, invoke } from '@tauri-apps/api/core'
import type { Adapter, SaveLabels, StreamMessage } from './types'

/**
 * The adapter inside the Tauri window: the Rust side spawns `ya-line` and streams its lines. The
 * end of the output travels on the same channel as the lines, so nothing is lost or reordered.
 */
export class TauriAdapter implements Adapter {
  run(args: string[], onLine: (line: string) => void): Promise<number> {
    return new Promise((resolve, reject) => {
      const channel = new Channel<StreamMessage>()
      channel.onmessage = (message) => {
        if ('line' in message) onLine(message.line)
        else resolve(message.exit ?? -1)
      }
      invoke('run', { args, onLine: channel }).catch(reject)
    })
  }

  async subscribeStatus(onLine: (line: string) => void, onEnd: () => void): Promise<() => void> {
    const channel = new Channel<StreamMessage>()
    let ended = false
    channel.onmessage = (message) => {
      if ('line' in message) onLine(message.line)
      else if (!ended) {
        ended = true
        onEnd()
      }
    }
    const id = await invoke<number>('subscribe_status', { onLine: channel })
    return () => {
      ended = true
      void invoke('unsubscribe', { id })
    }
  }

  async copyText(text: string): Promise<void> {
    await invoke('copy_text', { text })
  }

  saveText(text: string, labels: SaveLabels): Promise<boolean> {
    return invoke<boolean>('save_text', { text, labels })
  }

  async quit(): Promise<void> {
    await invoke('quit')
  }
}
