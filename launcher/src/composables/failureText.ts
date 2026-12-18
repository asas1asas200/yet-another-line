import type { Failure } from './flow'

/**
 * What the window says for a failure: the error code's translated message, else why ya-line ended.
 */
export function failureText(
  failure: Omit<Failure, 'activity'>,
  t: (key: string, params?: Record<string, unknown>) => string,
  te: (key: string) => boolean,
): string {
  if (failure.error) {
    const key = `error.codes.${failure.error.code}.message`
    return te(key) ? t(key) : failure.error.message
  }
  if (failure.exitCode === null) return t('error.noYaLine')
  return t('error.ended', { status: failure.exitCode })
}
