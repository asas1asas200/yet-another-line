<script setup lang="ts">
import {
  computed,
  onBeforeUnmount,
  onMounted,
  reactive,
  ref,
  shallowRef,
  watch,
  watchEffect,
} from 'vue'
import { useI18n } from 'vue-i18n'
import { mdiCogOutline } from '@mdi/js'
import { createAdapter, type Adapter } from './adapter'
import StatusCard from './components/StatusCard.vue'
import SettingsDialog from './settings/SettingsDialog.vue'
import { createFlow } from './composables/flow'
import { noteApplicationState } from './composables/setting'
import { createYalState, followStatus, readSetting } from './composables/yal'
import { resolveLocale, setLocale, systemLanguages } from './i18n'

const { t } = useI18n()
const yal = createYalState()
const flow = createFlow(yal)
/** The language is settled before any state is shown, so nothing flashes in another language. */
const ui = reactive({ languageSettled: false })
/** The adapter, once made; the settings dialog needs it. */
const adapter = shallowRef<Adapter | null>(null)
const settingsOpen = ref(false)
/** The settings button's tooltip: what it does, or why it cannot be used yet. */
const settingsWhy = computed(() => {
  if (yal.unavailable) return t('action.why.noYal')
  return adapter.value ? t('settings.open') : t('action.why.checking')
})
let unsubscribe: (() => void) | undefined

watchEffect(() => {
  document.title = t('app.name')
})

// The settings say a change needs a restart only while the application runs.
watch(() => yal.status.state, noteApplicationState, { immediate: true })

onMounted(async () => {
  let made: Adapter
  try {
    made = await createAdapter()
  } catch {
    yal.unavailable = true
    yal.loading = false
    ui.languageSettled = true
    return
  }
  adapter.value = made
  const language = readSetting(made, 'general.language')
    .then(({ value, error }) => {
      setLocale(resolveLocale(value, systemLanguages()))
      if (error) yal.failure = error
    })
    .catch(() => setLocale(resolveLocale(undefined, systemLanguages())))
    .finally(() => {
      ui.languageSettled = true
    })
  flow.attach(made)
  unsubscribe = await followStatus(made, yal)
  await language
})

onBeforeUnmount(() => unsubscribe?.())
window.addEventListener('pagehide', () => unsubscribe?.())
</script>

<template>
  <v-app>
    <v-app-bar flat border="b" density="comfortable">
      <v-app-bar-title>
        <span class="text-accent font-weight-bold" data-testid="product">{{ t('app.name') }}</span>
      </v-app-bar-title>
      <template #append>
        <v-tooltip :text="settingsWhy" location="bottom">
          <template #activator="{ props: activator }">
            <span v-bind="activator" data-testid="open-settings-area">
              <v-btn
                icon
                :disabled="!adapter || yal.unavailable"
                :aria-label="t('settings.open')"
                data-testid="open-settings"
                @click="settingsOpen = true"
              >
                <v-icon :icon="mdiCogOutline" />
              </v-btn>
            </span>
          </template>
        </v-tooltip>
      </template>
    </v-app-bar>
    <SettingsDialog v-if="adapter" v-model="settingsOpen" :adapter="adapter" :status="yal.status" />
    <v-main>
      <v-container class="pa-6" style="max-width: 560px">
        <StatusCard
          :yal="yal"
          :flow="flow.state"
          :settled="ui.languageSettled"
          :adapter="adapter"
          @run="(activity) => flow.run(activity)"
        />
      </v-container>
    </v-main>
  </v-app>
</template>
