<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { mdiDownload } from '@mdi/js'
import type { Adapter } from '../adapter/types'
import { failureText } from '../composables/failureText'
import { resetFor } from '../composables/reset'
import { runtimesFor } from '../composables/runtime'
import type { YaLineState } from '../composables/ya-line'
import { formatBytes } from '../format/bytes'
import { managedText } from '../format/runtime'
import ProgressLine from './ProgressLine.vue'

/**
 * Says that the Compatibility list recommends another Runtime than the one the application runs on
 * (`runtime.update`, `docs/runtime.md`), by its Wine version and the revision of ya-line's fixes it
 * carries, which tells two Runtimes of one Wine version apart: Update, with the size it downloads,
 * installs it and has the application run on it from its next start (`ya-line runtime update`), as
 * the Runtime settings do, and shows its progress. The update is the window's, so that it goes on,
 * and shows, in the Runtime settings too; the notice goes once the status offers no update.
 */
const props = defineProps<{ yaLine: YaLineState; adapter: Adapter | null }>()
const { t, te, locale } = useI18n()

const runtimes = props.adapter ? runtimesFor(props.adapter) : null
const reset = props.adapter ? resetFor(props.adapter) : null

const status = computed(() => props.yaLine.status)

/** The Runtime the list recommends, in words. */
const name = computed(() =>
  managedText(
    t,
    status.value['runtime.update'] ?? '',
    status.value['runtime.update.version'] ?? '',
  ),
)

const updating = computed(() => runtimes?.state.busy === 'update')

/** Update's words: with the size it downloads, or that it downloads nothing, as ya-line says. */
const label = computed(() => {
  if (updating.value) return t('status.runtimeUpdate.updating')
  const named = status.value['runtime.update.size'] ?? ''
  const size = Number(named)
  if (named !== '' && size === 0) return t('status.runtimeUpdate.updateKept')
  return Number.isFinite(size) && size > 0
    ? t('status.runtimeUpdate.update', { size: formatBytes(size, locale.value) })
    : t('status.runtimeUpdate.updateNoSize')
})

/** Why Update cannot be pressed now, or '' when it can. */
const why = computed(() => {
  if (!runtimes) return t('status.loading')
  if (updating.value) return t('status.runtimeUpdate.updating')
  if (runtimes.state.busy) return t('settings.saving')
  if (reset?.state.running) return t('action.why.reset')
  return ''
})

/** Why the update failed; another change that failed is the Runtime settings' to say. */
const failure = computed(() => {
  const failed = runtimes?.state.actionFailure
  return failed?.action === 'update' ? failureText(failed.failure, t, te) : ''
})
</script>

<template>
  <v-alert type="info" variant="tonal" data-testid="runtime-update-notice">
    <div data-testid="runtime-update-text">
      {{ t('status.runtimeUpdate.text', { runtime: name }) }}
    </div>
    <ProgressLine
      v-if="updating && runtimes?.state.progress"
      class="mt-3"
      :progress="runtimes.state.progress"
    />
    <v-tooltip :text="why" :disabled="!why" location="bottom">
      <template #activator="{ props: activator }">
        <span v-bind="activator" class="d-inline-block mt-3" data-testid="runtime-update-area">
          <v-btn
            color="primary"
            variant="tonal"
            :prepend-icon="mdiDownload"
            :loading="updating"
            :disabled="!!why"
            data-testid="runtime-update-install"
            @click="runtimes?.update()"
          >
            {{ label }}
          </v-btn>
        </span>
      </template>
    </v-tooltip>
    <div v-if="failure" class="text-body-small mt-3" data-testid="runtime-update-error">
      {{ failure }}
    </div>
  </v-alert>
</template>
