import type { FakeAdapter, FakeScenario } from './fake'
import { TauriAdapter } from './tauri'
import type { Adapter } from './types'

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown
    __yalFakeScenario?: FakeScenario
    __yalFake?: FakeAdapter
  }
}

/** An adapter for a production page outside the Launcher window: yal is out of reach. */
class Unreachable implements Adapter {
  run(): Promise<number> {
    return Promise.reject(new Error('the yal command is out of reach'))
  }
  subscribeStatus(): Promise<() => void> {
    return Promise.reject(new Error('the yal command is out of reach'))
  }
  copyText(): Promise<void> {
    return Promise.reject(new Error('the desktop is out of reach'))
  }
  saveText(): Promise<boolean> {
    return Promise.reject(new Error('the desktop is out of reach'))
  }
}

/**
 * The Tauri adapter inside the Launcher window. In development and test builds, a plain browser
 * gets the fake adapter; production builds do not contain it.
 */
export async function createAdapter(): Promise<Adapter> {
  if (window.__TAURI_INTERNALS__) return new TauriAdapter()
  if (import.meta.env.MODE === 'production') return new Unreachable()
  const { FakeAdapter } = await import('./fake')
  const fake = new FakeAdapter(window.__yalFakeScenario)
  window.__yalFake = fake
  return fake
}

export type { Adapter }
