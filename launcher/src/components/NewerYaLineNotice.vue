<script setup lang="ts">
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { mdiOpenInNew } from '@mdi/js'
import type { Adapter } from '../adapter/types'
import type { Failure } from '../composables/flow'
import { failureText } from '../composables/failureText'
import { runCommand, type YaLineState } from '../composables/ya-line'
import ErrorAlert from './ErrorAlert.vue'

/**
 * Says that the Compatibility list names a ya-line newer than this one (`ya-line.newer=yes`), and
 * offers its download page, which `ya-line compatibility open-download-page` opens in the web
 * browser. Nothing is downloaded: the user downloads from the page. /
 */
const props = defineProps<{ yaLine: YaLineState; adapter: Adapter | null }>()
const { t, te } = useI18n()

const opening = ref(false)
/** Why the page could not be opened; null when it could. */
const failure = ref<Omit<Failure, 'activity'> | null>(null)

async function open(): Promise<void> {
  if (!props.adapter) return
  opening.value = true
  failure.value = null
  try {
    const { error, exitCode } = await runCommand(props.adapter, [
      'compatibility',
      'open-download-page',
    ])
    if (error || exitCode !== 0) failure.value = { error, exitCode }
  } catch {
    // ya-line itself could not be run.
    failure.value = { error: null, exitCode: null }
  }
  opening.value = false
}
</script>

<template>
  <v-alert type="info" variant="tonal" data-testid="newer-ya-line">
    <div data-testid="newer-ya-line-text">
      {{ t('status.newer.text', { version: yaLine.status['ya-line.newest'] ?? '' }) }}
    </div>
    <v-tooltip :disabled="!opening" location="top" :text="t('action.why.wait')">
      <template #activator="{ props: tooltip }">
        <span v-bind="tooltip" class="d-inline-block mt-3" data-testid="newer-ya-line-open-area">
          <v-btn
            variant="text"
            :append-icon="mdiOpenInNew"
            :loading="opening"
            :disabled="opening || !adapter"
            data-testid="newer-ya-line-open"
            @click="open"
          >
            {{ opening ? t('status.newer.opening') : t('status.newer.open') }}
          </v-btn>
        </span>
      </template>
    </v-tooltip>
    <ErrorAlert
      v-if="failure?.error"
      class="mt-3"
      :error="failure.error"
      testid="newer-ya-line-error"
    />
    <div v-else-if="failure" class="text-body-small mt-3" data-testid="newer-ya-line-error">
      {{ failureText(failure, t, te) }}
    </div>
  </v-alert>
</template>
