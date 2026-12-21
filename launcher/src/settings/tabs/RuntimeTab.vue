<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import type { Adapter } from '../../adapter/types'
import ProgressLine from '../../components/ProgressLine.vue'
import { failureText } from '../../composables/failureText'
import { resetFor } from '../../composables/reset'
import { runtimesFor, type RuntimeEntry } from '../../composables/runtime'
import { createSetting } from '../../composables/setting'
import { formatBytes } from '../../format/bytes'
import { managedText, selectedRuntime } from '../../format/runtime'

/**
 * Runtime: the Runtime the application runs on, as the status says; the update the Compatibility
 * list offers, with its size, which downloads nothing until it is pressed; going back to the
 * Runtime kept from before the last update; the Runtimes ya-line keeps, with their Wine version and
 * size; and the system's Wine, or a Wine at a path, for those who want another. A change reaches a
 * running application when it restarts.
 *
 * Enter in the path's field does as the button beside it, when it is pressed: of one that accepts
 * what an input method composed, WebKitGTK gives the page the release alone as Enter.
 */
const props = defineProps<{ adapter: Adapter; status?: Record<string, string> }>()
const { t, te, locale } = useI18n()
// The window's, not this tab's: an update goes on, and is shown, when the Settings open again.
const runtimes = runtimesFor(props.adapter)
const reset = resetFor(props.adapter)
const selection = createSetting(props.adapter, 'runtime.selected')
const path = ref('')

const status = computed(() => props.status ?? {})

/**
 * A kept Runtime in words: its Wine version and the revision of ya-line's fixes it carries, which
 * tells apart two kept Runtimes of one Wine version, as an update from one revision to the next keeps.
 */
function keptName(entry: RuntimeEntry): string {
  return managedText(t, entry.id, entry.version)
}

/** The selected Runtime, as the status says it: its kind and version, or why that is not known. */
const inUse = computed(() => selectedRuntime(t, status.value))

/** Whether the selected Runtime is one the Compatibility list cannot know. */
const unlisted = computed(() => ['system', 'path'].includes(status.value['runtime.source'] ?? ''))

/** Each of ya-line's fixes, as `runtime.capabilities` names it, with what is missed without it. */
const FIXES: [capability: string, symptom: string][] = [
  ['calls', 'settings.runtime.symptoms.calls'],
  ['colour-emoji', 'settings.runtime.symptoms.colourEmoji'],
  ['video-messages', 'settings.runtime.symptoms.videoMessages'],
  ['monitor-layouts', 'settings.runtime.symptoms.monitorLayouts'],
  ['tiled-windows', 'settings.runtime.symptoms.tiledWindows'],
  ['dropped-files', 'settings.runtime.symptoms.droppedFiles'],
  ['work-area', 'settings.runtime.symptoms.workArea'],
  ['pasted-files', 'settings.runtime.symptoms.pastedFiles'],
  ['file-chooser', 'settings.runtime.symptoms.fileChooser'],
  ['screen-capture', 'settings.runtime.symptoms.screenCapture'],
]

/** What is missed, as one list in the window's language, joined by that language's separators. */
function listed(symptoms: string[]): string {
  if (symptoms.length < 2) return symptoms.join('')
  return (
    symptoms.slice(0, -1).join(t('settings.runtime.lacks.separator')) +
    t('settings.runtime.lacks.lastSeparator') +
    symptoms[symptoms.length - 1]
  )
}

/** What a Wine without any of ya-line's fixes misses: every symptom. */
const everySymptom = computed(() => listed(FIXES.map(([, symptom]) => t(symptom))))

/**
 * What the application misses on the selected Runtime, as the status names its capabilities
 * (`docs/runtime.md`): what it lacks of ya-line's fixes, that ya-line cannot tell, or nothing;
 * nothing either while the selection is not known.
 */
const lacks = computed(() => {
  const named = status.value['runtime.capabilities']
  if (!status.value['runtime.source'] || named === undefined || named === '') return ''
  if (named === 'unknown') return t('settings.runtime.lacks.unknown', { list: everySymptom.value })
  const has = new Set(named === 'none' ? [] : named.split(','))
  const missed = FIXES.filter(([capability]) => !has.has(capability)).map(([, symptom]) =>
    t(symptom),
  )
  if (missed.length === 0) return ''
  return missed.length === 1
    ? t('settings.runtime.lacks.one', missed)
    : t('settings.runtime.lacks.many', { list: listed(missed) })
})

/**
 * Whether the application runs on another Runtime than the selected one, as it does after an
 * update or a Rollback made while it ran: the Environment was made ready with another (`stamp` is
 * `foreign`) until it restarts.
 */
const startedWithAnother = computed(
  () => status.value.state === 'running' && status.value.stamp === 'foreign',
)

/** The update the list offers, with its size, while it offers one. */
const offer = computed(() => {
  if (!status.value['runtime.update']) return undefined
  const size = Number(status.value['runtime.update.size'] ?? '')
  const version = managedText(
    t,
    status.value['runtime.update'] ?? '',
    status.value['runtime.update.version'] ?? '',
  )
  // Kept already, as after a Rollback: the update downloads nothing.
  if (size === 0 && status.value['runtime.update.size'] !== '') {
    return { version, label: t('settings.runtime.updateKept') }
  }
  return {
    version,
    label: t('settings.runtime.update', {
      size:
        Number.isFinite(size) && size > 0 ? formatBytes(size, locale.value) : t('settings.unknown'),
    }),
  }
})

/**
 * The Runtime kept from before the last update, while one is: its Wine, once ya-line has listed it.
 */
const previous = computed(() => {
  const id = status.value['runtime.previous']
  if (!id) return undefined
  const entry = (runtimes.state.runtimes ?? []).find((r) => r.id === id && r.source === 'managed')
  return entry?.version ? keptName(entry) : ''
})

const kept = computed(() =>
  (runtimes.state.runtimes ?? []).filter((r) => r.source === 'managed' && r.installed),
)
const system = computed(() =>
  (runtimes.state.runtimes ?? []).find((r) => r.source === 'system' && r.installed),
)

/** What a kept Runtime is to ya-line, with the space it takes. */
function keptAbout(entry: RuntimeEntry): string {
  const parts: string[] = []
  if (entry.selected === 'yes') parts.push(t('settings.runtime.selectedTag'))
  if (entry.kept === 'current') parts.push(t('settings.runtime.current'))
  if (entry.kept === 'previous') parts.push(t('settings.runtime.previous'))
  if (entry.recommended) parts.push(t('settings.runtime.recommended'))
  parts.push(
    entry.size === undefined ? t('settings.unknown') : formatBytes(entry.size, locale.value),
  )
  return parts.join(' · ')
}

/** Why the controls cannot be used now, or '' when they can. */
const busy = computed(() => {
  if (runtimes.state.busy === 'update') return t('settings.runtime.updating')
  if (runtimes.state.busy) return t('settings.saving')
  if (reset.state.running) return t('action.why.reset')
  if (runtimes.state.loading) return t('settings.loading')
  return ''
})

const failure = computed(() =>
  runtimes.state.failure ? failureText(runtimes.state.failure, t, te) : '',
)
const actionFailure = computed(() =>
  runtimes.state.actionFailure ? failureText(runtimes.state.actionFailure.failure, t, te) : '',
)

const pathValid = computed(() => path.value.startsWith('/') && !/[\n\r]/.test(path.value))
/** Why a Wine at a path cannot be chosen now, or '' when it can. */
const pathReason = computed(
  () => busy.value || (pathValid.value ? '' : t('settings.runtime.pathNeeded')),
)
/** Why the system's Wine cannot be chosen now, or '' when it can. */
const systemReason = computed(
  () => busy.value || (system.value ? '' : t('settings.runtime.noSystem')),
)
/** Why the Rollback cannot be made now, or '' when it can. */
const rollbackReason = computed(
  () => busy.value || (previous.value === undefined ? t('settings.runtime.noPrevious') : ''),
)
/** Why the recommended Runtime cannot be selected now, or '' when it can. */
const recommendedReason = computed(() => {
  if (busy.value) return busy.value
  if (selection.state.loading) return t('settings.loading')
  return selection.state.value === 'recommended' ? t('settings.runtime.followingRecommended') : ''
})

async function usePath(): Promise<void> {
  if (await runtimes.use(path.value)) path.value = ''
  await selection.load()
}

async function use(choice: string): Promise<void> {
  await runtimes.use(choice)
  await selection.load()
}

async function rollback(): Promise<void> {
  await runtimes.rollback()
  await selection.load()
}

onMounted(() => {
  // A change that runs asks for the list again once it is done.
  if (!runtimes.state.busy) void runtimes.load()
  void selection.load()
})
</script>

<template>
  <div class="pa-6">
    <v-alert
      v-for="text in [failure, actionFailure].filter((x) => x)"
      :key="text"
      type="error"
      variant="tonal"
      density="compact"
      class="mb-4"
      data-testid="runtime-failure"
    >
      {{ text }}
    </v-alert>

    <h3 class="text-title-small mb-2">{{ t('settings.runtime.selected') }}</h3>
    <p class="text-body-medium" data-testid="runtime-in-use">{{ inUse }}</p>
    <p v-if="startedWithAnother" class="text-body-medium mt-1" data-testid="runtime-next-start">
      {{ t('settings.runtime.nextStart') }}
    </p>
    <p v-if="unlisted" class="text-body-medium mt-1" data-testid="runtime-unlisted">
      {{ t('settings.runtime.unlisted') }}
    </p>
    <v-alert
      v-if="lacks"
      type="warning"
      variant="tonal"
      density="compact"
      class="mt-2"
      data-testid="runtime-lacks"
    >
      {{ lacks }}
    </v-alert>

    <div v-if="offer" class="mt-4" data-testid="runtime-offer">
      <p class="text-body-medium mb-2">
        {{ t('settings.runtime.offer', { runtime: offer.version }) }}
      </p>
      <v-tooltip :text="busy" :disabled="!busy" location="bottom">
        <template #activator="{ props: activator }">
          <span v-bind="activator" data-testid="runtime-update-area">
            <v-btn
              color="primary"
              variant="tonal"
              :disabled="!!busy"
              data-testid="runtime-update"
              @click="runtimes.update()"
            >
              {{ offer.label }}
            </v-btn>
          </span>
        </template>
      </v-tooltip>
    </div>
    <ProgressLine v-if="runtimes.state.progress" :progress="runtimes.state.progress" class="mt-2" />

    <div class="mt-4" data-testid="runtime-previous">
      <p v-if="previous !== undefined" class="text-body-medium mb-2">
        {{ t('settings.runtime.rollbackHint') }}
      </p>
      <v-tooltip :text="rollbackReason" :disabled="!rollbackReason" location="bottom">
        <template #activator="{ props: activator }">
          <span v-bind="activator" data-testid="runtime-rollback-area">
            <v-btn
              color="warning"
              variant="tonal"
              :disabled="!!rollbackReason"
              data-testid="runtime-rollback"
              @click="rollback"
            >
              {{
                previous
                  ? t('settings.runtime.rollback', { runtime: previous })
                  : t('settings.runtime.rollbackGeneric')
              }}
            </v-btn>
          </span>
        </template>
      </v-tooltip>
    </div>

    <h3 class="text-title-small mt-6 mb-2">{{ t('settings.runtime.kept') }}</h3>
    <p
      v-if="runtimes.state.runtimes === undefined && runtimes.state.loading"
      data-testid="runtime-loading"
    >
      {{ t('settings.loading') }}
    </p>
    <template v-else-if="runtimes.state.runtimes !== undefined">
      <p v-if="kept.length === 0" class="text-body-medium" data-testid="runtime-kept-none">
        {{ t('settings.runtime.keptNone') }}
      </p>
      <v-list v-else density="compact" data-testid="runtime-kept">
        <v-list-item
          v-for="entry in kept"
          :key="entry.id"
          :title="keptName(entry)"
          :subtitle="keptAbout(entry)"
          :data-testid="`runtime-kept-${entry.id}`"
        />
      </v-list>
    </template>

    <h3 class="text-title-small mt-6 mb-2">{{ t('settings.runtime.other') }}</h3>
    <div class="d-flex flex-wrap ga-2">
      <v-tooltip :text="recommendedReason" :disabled="!recommendedReason" location="bottom">
        <template #activator="{ props: activator }">
          <span v-bind="activator" data-testid="runtime-use-recommended-area">
            <v-btn
              color="primary"
              variant="tonal"
              :disabled="!!recommendedReason"
              data-testid="runtime-use-recommended"
              @click="use('recommended')"
            >
              {{ t('settings.runtime.useRecommended') }}
            </v-btn>
          </span>
        </template>
      </v-tooltip>
      <v-tooltip :text="systemReason" :disabled="!systemReason" location="bottom">
        <template #activator="{ props: activator }">
          <span v-bind="activator" data-testid="runtime-use-system-area">
            <v-btn
              color="primary"
              variant="tonal"
              :disabled="!!systemReason"
              data-testid="runtime-use-system"
              @click="use('system')"
            >
              {{
                system
                  ? t('settings.runtime.useSystem', { version: system.version })
                  : t('settings.runtime.useSystemNone')
              }}
            </v-btn>
          </span>
        </template>
      </v-tooltip>
    </div>
    <div class="d-flex align-start mt-4" style="gap: 8px">
      <v-text-field
        v-model="path"
        :label="t('settings.runtime.path')"
        :hint="t('settings.runtime.pathHint')"
        density="compact"
        data-testid="runtime-path"
        @keydown.enter="!$event.isComposing && !pathReason && usePath()"
      />
      <v-tooltip :text="pathReason" :disabled="!pathReason" location="bottom">
        <template #activator="{ props: activator }">
          <span v-bind="activator" data-testid="runtime-path-use-area">
            <v-btn
              color="primary"
              variant="tonal"
              :disabled="!!pathReason"
              data-testid="runtime-path-use"
              @click="usePath"
            >
              {{ t('settings.runtime.use') }}
            </v-btn>
          </span>
        </template>
      </v-tooltip>
    </div>
    <p class="text-body-medium mt-2" data-testid="runtime-other-lacks">
      {{ t('settings.runtime.otherLacks', { list: everySymptom }) }}
    </p>
    <p v-if="runtimes.state.restart" class="text-body-medium mt-4" data-testid="runtime-restart">
      {{ t('settings.restart') }}
    </p>
  </div>
</template>
