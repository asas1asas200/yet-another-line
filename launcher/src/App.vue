<script setup lang="ts">
import { onBeforeUnmount, onMounted, reactive, watchEffect } from 'vue'
import { useI18n } from 'vue-i18n'
import { createAdapter } from './adapter'
import StatusCard from './components/StatusCard.vue'
import { createFlow } from './composables/flow'
import { createYalState, followStatus, readSetting } from './composables/yal'
import { resolveLocale, setLocale, systemLanguages } from './i18n'

const { t } = useI18n()
const yal = createYalState()
const flow = createFlow(yal)
/** The language is settled before any state is shown, so nothing flashes in another language. */
const ui = reactive({ languageSettled: false })
let unsubscribe: (() => void) | undefined

watchEffect(() => {
  document.title = t('app.name')
})

onMounted(async () => {
  let adapter
  try {
    adapter = await createAdapter()
  } catch {
    yal.unavailable = true
    yal.loading = false
    ui.languageSettled = true
    return
  }
  const language = readSetting(adapter, 'general.language')
    .then(({ value, error }) => {
      setLocale(resolveLocale(value, systemLanguages()))
      if (error) yal.failure = error
    })
    .catch(() => setLocale(resolveLocale(undefined, systemLanguages())))
    .finally(() => {
      ui.languageSettled = true
    })
  flow.attach(adapter)
  unsubscribe = await followStatus(adapter, yal)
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
    </v-app-bar>
    <v-main>
      <v-container class="pa-6" style="max-width: 560px">
        <StatusCard
          :yal="yal"
          :flow="flow.state"
          :settled="ui.languageSettled"
          @run="(activity) => flow.run(activity)"
        />
      </v-container>
    </v-main>
  </v-app>
</template>
