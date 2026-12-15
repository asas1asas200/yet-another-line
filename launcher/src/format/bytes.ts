const UNITS = ['kilobyte', 'megabyte', 'gigabyte'] as const

/**
 * A number of bytes in the largest decimal unit that keeps it at least 1, kilobytes at the least,
 * as `locale` writes it.
 */
export function formatBytes(bytes: number, locale: string): string {
  let value = bytes / 1000
  let unit = 0
  while (value >= 1000 && unit < UNITS.length - 1) {
    value /= 1000
    unit += 1
  }
  return new Intl.NumberFormat(locale, {
    style: 'unit',
    unit: UNITS[unit],
    unitDisplay: 'short',
    maximumFractionDigits: 1,
  }).format(value)
}
