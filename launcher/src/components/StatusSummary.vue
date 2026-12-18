<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { mdiCheckCircle, mdiCircleOutline, mdiHelpCircleOutline } from '@mdi/js'
import type { YaLineState } from '../composables/ya-line'

/**
 * The status summary: the state, the Unread indicator, the application's version, what the
 * Compatibility list says of that version with the selected Runtime, and the Runtime's version.
 * Each says unknown until a status record has confirmed it.
 */
const props = defineProps<{ yaLine: YaLineState }>()
const { t } = useI18n()

const KNOWN_STATES = ['not-installed', 'stopped', 'running', 'provisioning']

const state = computed(() => {
  const value = props.yaLine.status.state
  return value && KNOWN_STATES.includes(value) ? value : 'unknown'
})

const stateIcon = computed(() => {
  if (state.value === 'running') return mdiCheckCircle
  if (state.value === 'unknown') return mdiHelpCircleOutline
  return mdiCircleOutline
})

const stateColor = computed(() => (state.value === 'running' ? 'success' : undefined))

/** A value and whether a status record confirmed it. */
interface Shown {
  text: string
  known: boolean
}

const unknown = (): Shown => ({ text: t('status.summary.unknown'), known: false })

/** Whether something is unread: a yes or no only when ya-line says so, never a count. */
const unread = computed<Shown>(() => {
  const value = props.yaLine.status.unread
  if (value === 'yes') return { text: t('status.summary.unreadYes'), known: true }
  if (value === 'no') return { text: t('status.summary.unreadNo'), known: true }
  return unknown()
})

const version = computed<Shown>(() => {
  const status = props.yaLine.status
  if (status['application.version']) return { text: status['application.version'], known: true }
  if (status.installed === 'no') return { text: t('status.summary.notInstalled'), known: true }
  return unknown()
})

const COMPATIBILITY = ['works', 'broken', 'untested']

/**
 * How the installed version fares with the selected Runtime by the Compatibility list: works, does
 * not work, untested, each only as ya-line says it; nothing installed when nothing is.
 */
const compatibility = computed<Shown>(() => {
  const status = props.yaLine.status
  const value = status['application.compatibility']
  if (value && COMPATIBILITY.includes(value)) {
    return { text: t(`status.compatibility.${value}`), known: true }
  }
  if (status.installed === 'no') return { text: t('status.summary.notInstalled'), known: true }
  return unknown()
})

const runtime = computed<Shown>(() => {
  const status = props.yaLine.status
  const wine = status['runtime.version']
  if (status['runtime.state'] === 'ready' && wine) {
    if (status['runtime.source'] === 'system') {
      return { text: t('status.summary.systemWine', { version: wine }), known: true }
    }
    if (status['runtime.source'] === 'path') {
      return { text: t('status.summary.pathWine', { version: wine }), known: true }
    }
    return { text: t('status.summary.wine', { version: wine }), known: true }
  }
  if (status['runtime.state'] === 'missing') {
    return { text: t('status.summary.notInstalled'), known: true }
  }
  if (status['runtime.state'] === 'broken') {
    return { text: t('status.summary.notWorking'), known: true }
  }
  return unknown()
})

/**
 * What more there is to say of the selected Runtime: that the application runs on another until
 * it restarts, that the Compatibility list cannot know one the user chose (the system's Wine or
 * one at a path), or the update it recommends.
 */
const runtimeNotes = computed<string[]>(() => {
  const status = props.yaLine.status
  const notes: string[] = []
  // After an update or a Rollback made while the application runs, it runs on the Runtime it
  // started with, which the Environment's stamp names, until it restarts.
  if (status.state === 'running' && status.stamp === 'foreign') {
    notes.push(t('status.summary.runtimeNextStart'))
  }
  if (['system', 'path'].includes(status['runtime.source'] ?? '')) {
    notes.push(t('status.summary.runtimeUnlisted'))
  }
  if (status['runtime.update']) {
    notes.push(
      t('status.summary.runtimeUpdate', { version: status['runtime.update.version'] ?? '' }),
    )
  }
  return notes
})
</script>

<template>
  <v-table density="compact" data-testid="summary">
    <tbody>
      <tr>
        <th scope="row" style="width: 40%">{{ t('status.summary.state') }}</th>
        <td>
          <div v-if="yaLine.loading" class="d-flex align-center ga-2" data-testid="status-loading">
            <v-progress-circular indeterminate size="16" width="2" />
            <span>{{ t('status.loading') }}</span>
          </div>
          <div
            v-else
            class="d-flex align-center ga-2"
            data-testid="status-state"
            :data-state="state"
          >
            <v-icon :icon="stateIcon" :color="stateColor" size="small" />
            <span>{{ t(`status.state.${state}`) }}</span>
          </div>
        </td>
      </tr>
      <tr>
        <th scope="row" style="width: 40%">{{ t('status.summary.unread') }}</th>
        <td data-testid="unread" :data-known="unread.known ? 'yes' : 'no'">
          {{ unread.text }}
        </td>
      </tr>
      <tr>
        <th scope="row" style="width: 40%">{{ t('status.summary.version') }}</th>
        <td data-testid="application-version" :data-known="version.known ? 'yes' : 'no'">
          {{ version.text }}
        </td>
      </tr>
      <tr>
        <th scope="row" style="width: 40%">{{ t('status.summary.compatibility') }}</th>
        <td
          data-testid="application-compatibility"
          :data-known="compatibility.known ? 'yes' : 'no'"
          :data-value="yaLine.status['application.compatibility'] ?? ''"
        >
          {{ compatibility.text }}
        </td>
      </tr>
      <tr>
        <th scope="row" style="width: 40%">{{ t('status.summary.runtime') }}</th>
        <td data-testid="runtime-version" :data-known="runtime.known ? 'yes' : 'no'">
          {{ runtime.text }}
          <div
            v-for="note in runtimeNotes"
            :key="note"
            class="text-body-small"
            data-testid="runtime-note"
          >
            {{ note }}
          </div>
        </td>
      </tr>
    </tbody>
  </v-table>
</template>
