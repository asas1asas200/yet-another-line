<script setup lang="ts">
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { mdiOpenInNew } from '@mdi/js'
import type { Adapter } from '../adapter/types'
import type { Failure } from '../composables/flow'
import { failureText } from '../composables/failureText'
import { runCommand, type YalState } from '../composables/yal'
import ErrorAlert from './ErrorAlert.vue'

/**
 * Says that the Compatibility list names a yal newer than this one (`yal.newer=yes`), and offers
 * its download page, which `yal compatibility open-download-page` opens in the web browser.
 * Nothing is downloaded: the user downloads from the page.
 */
const props = defineProps<{ yal: YalState; adapter: Adapter | null }>()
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
    // yal itself could not be run.
    failure.value = { error: null, exitCode: null }
  }
  opening.value = false
}
</script>

<template>
  <v-alert type="info" variant="tonal" data-testid="newer-yal">
    <div data-testid="newer-yal-text">
      {{ t('status.newer.text', { version: yal.status['yal.newest'] ?? '' }) }}
    </div>
    <v-tooltip :disabled="!opening" location="top" :text="t('action.why.wait')">
      <template #activator="{ props: tooltip }">
        <span v-bind="tooltip" class="d-inline-block mt-3" data-testid="newer-yal-open-area">
          <v-btn
            color="primary"
            variant="flat"
            :append-icon="mdiOpenInNew"
            :loading="opening"
            :disabled="opening || !adapter"
            data-testid="newer-yal-open"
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
      testid="newer-yal-error"
    />
    <div v-else-if="failure" class="text-body-small mt-3" data-testid="newer-yal-error">
      {{ failureText(failure, t, te) }}
    </div>
  </v-alert>
</template>
