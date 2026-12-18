<script setup lang="ts">
import { computed, onMounted } from 'vue'
import { useI18n } from 'vue-i18n'
import type { Adapter } from '../../adapter/types'
import { failureText } from '../../composables/failureText'
import { createSetting } from '../../composables/setting'

/**
 * Notifications: how new messages announce themselves, through the application's own Popups,
 * Native notifications from the desktop's notification service, or both; and, beside the choice,
 * that the desktop has no notification service while the choice needs one.
 */
const props = defineProps<{ adapter: Adapter; status?: Record<string, string> }>()
const { t, te } = useI18n()

const mode = createSetting(props.adapter, 'notifications.mode')

const MODES = ['popups', 'native', 'both'] as const
const modes = computed(() =>
  MODES.map((value) => ({ value, title: t(`settings.notifications.modes.${value}`) })),
)

/** Why the select cannot be used now, or '' when it can. */
const busy = computed(() => {
  if (mode.state.loading) return t('settings.loading')
  return mode.state.saving ? t('settings.saving') : ''
})
const messages = computed(() => {
  if (mode.state.loading) return [t('settings.loading')]
  return [t('settings.notifications.hint'), ...(mode.state.restart ? [t('settings.restart')] : [])]
})
const errors = computed(() => (mode.state.failure ? [failureText(mode.state.failure, t, te)] : []))

/** Whether the choice needs a notification service that ya-line found the desktop without. */
const missing = computed(
  () =>
    (mode.state.value === 'native' || mode.state.value === 'both') &&
    props.status?.notifications === 'none',
)

async function choose(value: string): Promise<void> {
  await mode.change(value)
}

onMounted(() => {
  void mode.load()
})
</script>

<template>
  <div class="pa-6">
    <v-tooltip :text="busy" :disabled="!busy" location="bottom">
      <template #activator="{ props: activator }">
        <div v-bind="activator" data-testid="setting-notifications-area">
          <v-select
            :label="t('settings.notifications.mode')"
            :items="modes"
            :model-value="mode.state.value"
            :loading="!!busy"
            :disabled="!!busy"
            :messages="messages"
            :error-messages="errors"
            variant="outlined"
            data-testid="setting-notifications"
            @update:model-value="choose"
          >
            <!-- Vuetify sets a hint's lines 12 pixels apart, which CJK glyphs overflow when a hint
                 wraps: the hint takes the small body text's line height. -->
            <template #message="{ message }">
              <span class="text-body-small">{{ message }}</span>
            </template>
          </v-select>
        </div>
      </template>
    </v-tooltip>
    <v-alert
      v-if="missing"
      type="warning"
      variant="tonal"
      density="compact"
      class="mt-4"
      data-testid="notifications-missing"
    >
      {{ t('settings.notifications.missing') }}
    </v-alert>
  </div>
</template>
