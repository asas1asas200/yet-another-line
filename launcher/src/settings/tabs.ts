import type { Component } from 'vue'
import {
  mdiBellOutline,
  mdiFolderOutline,
  mdiInformationOutline,
  mdiKeyboardOutline,
  mdiMonitor,
  mdiPackageVariantClosed,
  mdiTune,
  mdiWrenchOutline,
} from '@mdi/js'

/** The settings dialog's tabs, in the order it shows them. */
export const TABS = [
  { id: 'general', icon: mdiTune },
  { id: 'notifications', icon: mdiBellOutline },
  { id: 'input', icon: mdiKeyboardOutline },
  { id: 'display', icon: mdiMonitor },
  { id: 'files', icon: mdiFolderOutline },
  { id: 'runtime', icon: mdiPackageVariantClosed },
  { id: 'maintenance', icon: mdiWrenchOutline },
  { id: 'about', icon: mdiInformationOutline },
] as const

export type TabId = (typeof TABS)[number]['id']

/**
 * A tab's content is one component, `tabs/<Name>Tab.vue`, found here by its file name: a ticket
 * that fills a tab adds that one file and touches nothing else. Each takes the adapter as its
 * `adapter` property and the status ya-line reports now as its `status` property, which it only
 * reads; each declares both. A tab without content says it is not available yet.
 */
const found = import.meta.glob<Component>('./tabs/*Tab.vue', { eager: true, import: 'default' })

/** The tab a content file belongs to: `./tabs/GeneralTab.vue` belongs to `general`. */
export function tabOf(path: string): string {
  return (path.match(/([A-Za-z]+)Tab\.vue$/)?.[1] ?? '').toLowerCase()
}

/** Content files whose name matches no tab, so that a misnamed file cannot go unnoticed. */
export const stray: string[] = Object.keys(found).filter(
  (path) => !TABS.some((tab) => tab.id === tabOf(path)),
)

/** Each tab's content, for the tabs that have one. */
export const CONTENT: Partial<Record<TabId, Component>> = Object.fromEntries(
  Object.entries(found).map(([path, component]) => [tabOf(path), component]),
)
