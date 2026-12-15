import { describe, expect, it } from 'vitest'
import { CONTENT, TABS, stray, tabOf } from '../../src/settings/tabs'

describe('the settings tabs', () => {
  it('are the eight tabs, in order', () => {
    expect(TABS.map((tab) => tab.id)).toEqual([
      'general',
      'notifications',
      'input',
      'display',
      'files',
      'runtime',
      'maintenance',
      'about',
    ])
  })

  it('find each content file by its name', () => {
    expect(tabOf('./tabs/GeneralTab.vue')).toBe('general')
    expect(tabOf('./tabs/MaintenanceTab.vue')).toBe('maintenance')
    expect(tabOf('./tabs/Notes.vue')).toBe('')
  })

  it('have no content file whose name matches no tab, and General has its content', () => {
    expect(stray).toEqual([])
    expect(Object.keys(CONTENT)).toContain('general')
  })
})
