/** A translation function, as `useI18n` gives one. */
type Translate = (key: string, params?: Record<string, unknown>) => string

/** A Runtime in words: which kind of Wine it is, with its version. */
export function wineText(t: Translate, source: string, version: string): string {
  if (source === 'system') return t('status.summary.systemWine', { version })
  if (source === 'path') return t('status.summary.pathWine', { version })
  return t('status.summary.wine', { version })
}

/**
 * The revision of ya-line's fixes a managed Runtime's identifier names, its last part
 * (`kron4ek-11.21-wow64-ya-line4`: `ya-line4`, `docs/runtime.md`), or '' for one without them.
 */
export function revision(id: string): string {
  return /-(ya-line\d+)$/.exec(id)?.[1] ?? ''
}

/**
 * A managed Runtime in words: its Wine version, and the revision of ya-line's fixes it carries, which
 * tells two Runtimes of one Wine version apart.
 */
export function managedText(t: Translate, id: string, version: string): string {
  const fixes = revision(id)
  if (!version) return id
  return fixes
    ? t('status.summary.wineRevision', { version, revision: fixes })
    : t('status.summary.wine', { version })
}

/** The selected Runtime, as the status says it: its kind and version, or why that is not known. */
export function selectedRuntime(t: Translate, status: Record<string, string>): string {
  const version = status['runtime.version']
  if (status['runtime.state'] === 'ready' && version)
    return wineText(t, status['runtime.source'] ?? '', version)
  if (status['runtime.state'] === 'missing') return t('status.summary.notInstalled')
  if (status['runtime.state'] === 'broken') return t('status.summary.notWorking')
  return t('settings.unknown')
}
