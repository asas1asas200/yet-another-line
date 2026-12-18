<script setup lang="ts">
import { computed, onMounted } from 'vue'
import { useI18n } from 'vue-i18n'
import type { Adapter } from '../../adapter/types'
import { failureText } from '../../composables/failureText'
import { createSetting } from '../../composables/setting'

/**
 * Whether the application starts, hidden, when the user logs in (`general.start_on_login`,
 * `docs/desktop.md`), a switch with a sentence that says what it does and, where the status finds
 * no tray, how to show the application then. The General tab shows it, and so does the guide's
 * Menu and login page.
 */
const props = defineProps<{ adapter: Adapter; status?: Record<string, string> }>()
const { t, te } = useI18n()
const setting = createSetting(props.adapter, 'general.start_on_login')

/** Why the switch cannot be used now, or '' when it can. */
const busy = computed(() => {
  if (setting.state.loading) return t('settings.loading')
  if (setting.state.saving) return t('settings.saving')
  return setting.state.value === undefined ? t('settings.unknown') : ''
})
/** What starting on login does, and, where the status finds no tray, how to show the application. */
const messages = computed(() => {
  if (setting.state.loading) return [t('settings.loading')]
  return [
    t('settings.general.startOnLoginHint'),
    ...(props.status?.tray === 'none' ? [t('settings.general.startOnLoginNoTray')] : []),
  ]
})
const errors = computed(() =>
  setting.state.failure ? [failureText(setting.state.failure, t, te)] : [],
)

async function choose(on: boolean | null): Promise<void> {
  await setting.change(on ? 'true' : 'false')
}

onMounted(() => {
  void setting.load()
})
</script>

<template>
  <v-tooltip :text="busy" :disabled="!busy" location="bottom">
    <template #activator="{ props: activator }">
      <div v-bind="activator" data-testid="setting-start-on-login-area">
        <v-switch
          :label="t('settings.general.startOnLogin')"
          :model-value="setting.state.value === 'true'"
          :indeterminate="setting.state.value === undefined"
          :loading="setting.state.loading || setting.state.saving"
          :disabled="!!busy"
          :messages="messages"
          :error-messages="errors"
          color="primary"
          data-testid="setting-start-on-login"
          @update:model-value="choose"
        >
          <template #message="{ message }">
            <span class="text-body-small">{{ message }}</span>
          </template>
        </v-switch>
      </div>
    </template>
  </v-tooltip>
</template>
