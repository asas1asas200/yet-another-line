<script setup lang="ts">
import { computed, onMounted } from 'vue'
import { useI18n } from 'vue-i18n'
import type { Adapter } from '../../adapter/types'
import { failureText } from '../../composables/failureText'
import { createScale } from '../../composables/scale'
import { createSetting } from '../../composables/setting'

/**
 * The scale the application draws at (`display.scale`), Automatic naming ya-line's guess as
 * `ya-line scale` reports it. The Display tab shows the choice; the guide's Display page shows the
 * value in one line (`summary`) until Change asks for the choice. /
 */
const props = defineProps<{ adapter: Adapter; summary?: boolean }>()
const { t, te } = useI18n()
const setting = createSetting(props.adapter, 'display.scale')
const scale = createScale(props.adapter)

const PERCENTS = [100, 125, 150, 175, 200, 225, 250, 300] as const
/** What Automatic stands for: ya-line's guess once it has said it, loading or unknown before. */
const automatic = computed(() => {
  if (scale.state.loading) {
    return t('settings.display.scaleAutoNamed', { value: t('settings.loading') })
  }
  if (scale.state.guess === undefined || scale.state.source === 'unavailable') {
    return scale.state.failure
      ? t('settings.display.scaleAutoNamed', { value: t('settings.unknown') })
      : t('settings.display.scaleAutomatic')
  }
  return t('settings.display.scaleAuto', { percent: String(scale.state.guess) })
})
const scales = computed(() => [
  { value: 'auto', title: automatic.value },
  ...PERCENTS.map((percent) => ({
    value: String(percent),
    title: t('settings.display.percent', { percent: String(percent) }),
  })),
])
/** The value in words: the choice's title, loading while it is read, unknown when it is not one. */
const named = computed(() => {
  if (setting.state.loading) return t('settings.loading')
  return (
    scales.value.find((item) => item.value === setting.state.value)?.title ?? t('settings.unknown')
  )
})
/** Why the scale cannot be chosen now, or '' when it can. */
const busy = computed(() => {
  if (setting.state.loading) return t('settings.loading')
  return setting.state.saving ? t('settings.saving') : ''
})
const messages = computed(() => {
  if (setting.state.loading) return [t('settings.loading')]
  return [
    t('settings.display.scaleHint'),
    ...(scale.state.source === 'none' ? [t('settings.display.scaleUndetected')] : []),
    ...(setting.state.restart ? [t('settings.restart')] : []),
  ]
})
const errors = computed(() => [
  ...(setting.state.failure ? [failureText(setting.state.failure, t, te)] : []),
  ...(scale.state.failure ? [failureText(scale.state.failure, t, te)] : []),
])

async function choose(value: string): Promise<void> {
  await setting.change(value)
}

onMounted(() => {
  void setting.load()
  void scale.load()
})
</script>

<template>
  <div v-if="summary" data-testid="setting-scale-summary">
    <p class="text-body-medium">
      {{ t('guide.valueOf', { name: t('settings.display.scale'), value: named }) }}
    </p>
    <p v-if="scale.state.source === 'none'" class="text-body-small mt-1">
      {{ t('settings.display.scaleUndetected') }}
    </p>
    <p v-for="error in errors" :key="error" class="text-body-small text-error mt-1">
      {{ error }}
    </p>
  </div>
  <v-tooltip v-else :text="busy" :disabled="!busy" location="bottom">
    <template #activator="{ props: activator }">
      <div v-bind="activator" data-testid="setting-scale-area">
        <v-select
          :label="t('settings.display.scale')"
          :items="scales"
          :model-value="setting.state.value"
          :loading="!!busy"
          :disabled="!!busy"
          :messages="messages"
          :error-messages="errors"
          variant="outlined"
          data-testid="setting-scale"
          @update:model-value="choose"
        >
          <template #message="{ message }">
            <span class="text-body-small">{{ message }}</span>
          </template>
        </v-select>
      </div>
    </template>
  </v-tooltip>
</template>
