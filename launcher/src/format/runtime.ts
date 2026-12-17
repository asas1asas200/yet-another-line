/** A translation function, as `useI18n` gives one. */
type Translate = (key: string, params?: Record<string, unknown>) => string

/** A Runtime in words: which kind of Wine it is, with its version. */
export function wineText(t: Translate, source: string, version: string): string {
  if (source === 'system') return t('status.summary.systemWine', { version })
  if (source === 'path') return t('status.summary.pathWine', { version })
  return t('status.summary.wine', { version })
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
