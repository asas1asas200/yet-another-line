import { readFileSync } from 'node:fs'
import type { Page } from '@playwright/test'
import { HISTORY_KEY, type FakeAdapter, type FakeScenario } from '../../src/adapter/fake'

declare global {
  interface Window {
    __yaLineFakeScenario?: FakeScenario
    __yaLineFake?: FakeAdapter
  }
}

/** `ya-line notice` as ya-line reports it: whether the first-run notice is acknowledged. */
export function noticeLine(acknowledged: boolean): string {
  return `@@notice version=1 acknowledged=${acknowledged ? 'yes' : 'no'} terms=https://terms.line.me/line_terms?lang=en`
}

/**
 * Loads the window with the fake adapter set up for this scenario, and waits until the adapter is
 * there: the window imports it once its page has loaded, which takes a moment on a busy computer.
 */
export async function open(page: Page, scenario: FakeScenario): Promise<void> {
  await page.addInitScript((s) => {
    window.__yaLineFakeScenario = s
  }, scenario)
  await page.goto('/')
  await page.waitForFunction(() => window.__yaLineFake !== undefined)
}

export async function pushStatus(page: Page, line: string): Promise<void> {
  await page.waitForFunction(() => (window.__yaLineFake?.statusSubscribers ?? 0) > 0)
  await page.evaluate((l) => window.__yaLineFake!.pushStatus(l), line)
}

export async function endStatus(page: Page): Promise<void> {
  await page.evaluate(() => window.__yaLineFake!.endStatus())
}

/** Waits until a command waits at `hold: name`. */
export async function reached(page: Page, name: string): Promise<void> {
  await page.waitForFunction((n) => (window.__yaLineFake?.waiting(n) ?? 0) > 0, name)
}

/** Lets the commands waiting at `hold: name` go on. */
export async function release(page: Page, name: string): Promise<void> {
  await page.evaluate((n) => window.__yaLineFake!.release(n), name)
}

/** Waits until a run of a command line has ended. */
export async function ended(page: Page, command: string): Promise<void> {
  await page.waitForFunction((c) => window.__yaLineFake?.ended.includes(c) ?? false, command)
}

/** Every command line the window asked for in this tab, across reloads. */
export async function history(page: Page): Promise<string[]> {
  return page.evaluate(
    (key) => JSON.parse(sessionStorage.getItem(key) ?? '[]') as string[],
    HISTORY_KEY,
  )
}

/** How many times the window ran a command line. */
export async function count(page: Page, command: string): Promise<number> {
  return page.evaluate((c) => window.__yaLineFake!.count(c), command)
}

const DEFAULTS: Record<string, string> = {
  environment: 'default',
  state: 'not-installed',
  installed: 'no',
  session: 'stopped',
  supervisor: 'none',
  'supervisor.version': '',
  'supervisor.current': '',
  processes: '0',
  'windows.main': '0',
  'windows.popup': '0',
  'windows.shadow': '0',
  'windows.other': '0',
  tray: 'unknown',
  unread: 'unknown',
  notifications: 'unknown',
  stamp: 'unknown',
  'application.profile': 'stand-in',
  'application.version': '',
  'application.compatibility': '',
  'application.advisory': '',
  'ya-line.newest': '',
  'ya-line.newer': '',
  notice: 'yes',
  'runtime.id': 'kron4ek-11.21-wow64',
  'runtime.source': 'managed',
  'runtime.state': 'missing',
  'runtime.version': '',
  'runtime.update': '',
  'runtime.update.version': '',
  'runtime.update.size': '',
  'runtime.previous': '',
}

/** A status record as `ya-line status` writes one: every key, these values over the defaults. */
export function statusLine(fields: Record<string, string> = {}): string {
  const all = { ...DEFAULTS, ...fields }
  const pairs = Object.entries(all).map(([key, value]) => `${key}=${value === '' ? '""' : value}`)
  return `@@status ${pairs.join(' ')}`
}

const READY = { 'runtime.state': 'ready', 'runtime.version': '11.21' }

/**
 * The version of the ya-line the window runs, as the fake's Supervisor of that ya-line names it.
 */
export const THIS_VERSION = '0.1.0+1a2b3c4d5e6f'
const INSTALLED = {
  ...READY,
  installed: 'yes',
  stamp: 'fresh',
  'application.version': '1.0.0',
  'application.compatibility': 'works',
}

export const STATUS = {
  notInstalled: statusLine(),
  provisioning: statusLine({ state: 'provisioning', ...READY }),
  stopped: statusLine({ state: 'stopped', ...INSTALLED }),
  running: statusLine({
    state: 'running',
    session: 'running',
    supervisor: 'running',
    'supervisor.version': THIS_VERSION,
    'supervisor.current': 'yes',
    processes: '6',
    'windows.main': '1',
    ...INSTALLED,
  }),
}

/** `ya-line compatibility` as a build that fetches the list reports it, with these values over those. */
export function compatibilityLine(fields: Record<string, string> = {}): string {
  const all: Record<string, string> = {
    source: 'built-in',
    published: '2026-12-16T00:00:00Z',
    age: '0',
    address: 'https://compatibility.ya-line.invalid/compatibility-1.json',
    fetch: 'on',
    checked: '',
    outcome: '',
    reason: '',
    newest: '',
    newer: '',
    download: '',
    ...fields,
  }
  // A value with spaces or quotes is written between quotes, as ya-line writes it.
  const quoted = (value: string) =>
    value === '' || /[\s"\\]/.test(value) ? `"${value.replace(/["\\]/g, '\\$&')}"` : value
  const pairs = Object.entries(all).map(([key, value]) => `${key}=${quoted(value)}`)
  return `@@compatibility ${pairs.join(' ')}`
}

/** The old shorthand of the status tests. */
export const NOT_INSTALLED = STATUS.notInstalled

/**
 * The locales the General tab and the guide's Languages page offer for the application's language
 * and region, after the system's, each by its language's own name, as the translations name it,
 * and its locale's name.
 */
export const OFFERED_LOCALES: [string, string][] = [
  ['en', 'en_US.UTF-8'],
  ['ja', 'ja_JP.UTF-8'],
  ['zh-TW', 'zh_TW.UTF-8'],
  ['zh-HK', 'zh_HK.UTF-8'],
  ['zh-CN', 'zh_CN.UTF-8'],
  ['ko', 'ko_KR.UTF-8'],
  ['th', 'th_TH.UTF-8'],
  ['id', 'id_ID.UTF-8'],
]

/** The `config` record of the application's language and region, which reaches it at its next start. */
export function localeLine(value: string): string {
  return `@@config key=environment.default.locale value=${value} default=system set=${value === 'system' ? 'no' : 'yes'} restart=yes`
}

export interface Language {
  /** The system language the browser reports. */
  locale: string
  name: string
  messages: unknown
}

/** The window's translations into one language, as it ships them. */
function messages(file: string): unknown {
  return JSON.parse(readFileSync(new URL(`../../src/i18n/${file}.json`, import.meta.url), 'utf8'))
}

export const LANGUAGES: Language[] = [
  { locale: 'en-US', name: 'English', messages: messages('en') },
  { locale: 'ja-JP', name: 'Japanese', messages: messages('ja') },
  { locale: 'zh-TW', name: 'Traditional Chinese', messages: messages('zh-TW') },
]

/** A message of the window's translations, with its `{name}` parameters filled in. */
export function tr(messages: unknown, key: string, params: Record<string, string> = {}): string {
  let value = messages
  for (const part of key.split('.')) value = (value as Record<string, unknown>)?.[part]
  if (typeof value !== 'string') throw new Error(`no message ${key}`)
  return value.replace(/\{(\w+)\}/g, (_, name: string) => params[name] ?? `{${name}}`)
}
