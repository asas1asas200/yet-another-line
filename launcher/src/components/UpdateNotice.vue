<script setup lang="ts">
import { computed, onMounted } from 'vue'
import { useI18n } from 'vue-i18n'
import { mdiDownload, mdiOpenInNew, mdiRestart } from '@mdi/js'
import type { Adapter } from '../adapter/types'
import { failureText } from '../composables/failureText'
import { updateFor } from '../composables/update'
import type { YaLineState } from '../composables/ya-line'
import { formatBytes } from '../format/bytes'
import ErrorAlert from './ErrorAlert.vue'
import ProgressLine from './ProgressLine.vue'

/**
 * Says that the project's release page has a release newer than this ya-line
 * (`ya-line.newer=yes`, `docs/update.md`): Update, with the size of the AppImage it downloads,
 * which puts that release's AppImage in place of the one this window runs from
 * (`ya-line update install`) and shows its progress; and What's new, which opens the release's page
 * (`ya-line update open-page`). Where the AppImage cannot be replaced, it says why and offers the
 * page alone. Once the update is in place, it offers the new version's window
 * (`ya-line update relaunch`), and this window closes; what runs keeps running.
 */
const props = defineProps<{ yaLine: YaLineState; adapter: Adapter | null }>()
const { t, te, locale } = useI18n()

const update = props.adapter ? updateFor(props.adapter) : null

/** The newest version, as the status names it. */
const version = computed(() => props.yaLine.status['ya-line.newest'] ?? '')

/** Why the AppImage cannot be replaced here, in words; '' when it can, or before ya-line said. */
const manual = computed(() => {
  const why = update?.state.replaceable
  if (!why || why === 'yes') return ''
  const key = `status.update.manual.${why}`
  return te(key) ? t(key) : t('status.update.manual.other')
})

/** Update's words: with the size of the download when ya-line named it. */
const installLabel = computed(() => {
  if (update?.state.installing) return t('status.update.installing')
  const size = update?.state.size
  return size
    ? t('status.update.install', { size: formatBytes(size, locale.value) })
    : t('status.update.installNoSize')
})

const busy = computed(
  () =>
    !update ||
    update.state.loading ||
    update.state.installing ||
    update.state.opening ||
    update.state.relaunching,
)

const failure = computed(() => update?.state.failure ?? null)

onMounted(() => {
  if (!update) return
  // Reading again would forget an update under way, and why one failed.
  const { installing, installed, failure, replaceable } = update.state
  if (installing || installed || (failure && replaceable)) return
  void update.load()
})
</script>

<template>
  <v-alert type="info" variant="tonal" data-testid="update-notice">
    <template v-if="update?.state.installed">
      <div data-testid="update-installed">
        {{ t('status.update.installed', { version: update.state.installed }) }}
      </div>
      <v-btn
        class="mt-3"
        variant="tonal"
        :prepend-icon="mdiRestart"
        :loading="update.state.relaunching"
        :disabled="busy"
        data-testid="update-relaunch"
        @click="update.relaunch()"
      >
        {{
          update.state.relaunching ? t('status.update.relaunching') : t('status.update.relaunch')
        }}
      </v-btn>
    </template>
    <template v-else>
      <div data-testid="update-text">{{ t('status.update.text', { version }) }}</div>
      <div v-if="manual" class="text-body-small mt-2" data-testid="update-manual">{{ manual }}</div>
      <ProgressLine
        v-if="update?.state.installing && update.state.progress"
        class="mt-3"
        :progress="update.state.progress"
      />
      <div class="d-flex flex-wrap ga-3 mt-3">
        <v-btn
          v-if="update?.state.replaceable === 'yes'"
          variant="tonal"
          color="primary"
          :prepend-icon="mdiDownload"
          :loading="update.state.installing"
          :disabled="busy"
          data-testid="update-install"
          @click="update.install()"
        >
          {{ installLabel }}
        </v-btn>
        <v-btn
          variant="tonal"
          :append-icon="mdiOpenInNew"
          :loading="update?.state.opening"
          :disabled="busy"
          data-testid="update-page"
          @click="update?.openPage()"
        >
          {{ update?.state.opening ? t('status.update.opening') : t('status.update.notes') }}
        </v-btn>
      </div>
    </template>
    <ErrorAlert v-if="failure?.error" class="mt-3" :error="failure.error" testid="update-error" />
    <div v-else-if="failure" class="text-body-small mt-3" data-testid="update-error">
      {{ failureText(failure, t, te) }}
    </div>
  </v-alert>
</template>
