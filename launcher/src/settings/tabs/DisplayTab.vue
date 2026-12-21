<script setup lang="ts">
import { onMounted, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import type { Adapter } from '../../adapter/types'
import { fontsFor } from '../../composables/fonts'
import FontList from '../sections/FontList.vue'
import FontOffers from '../sections/FontOffers.vue'
import ScaleSetting from '../sections/ScaleSetting.vue'

/**
 * Display: the scale the application draws at (`display.scale`), Automatic naming ya-line's guess
 * as `ya-line scale` reports it; and the font that shows each language the application shows, and
 * emoji, as `ya-line fonts` reports it, with, for a language no font covers and for emoji, the
 * open-licence font ya-line offers to download into the Environment, with its size and licence.
 * Either reaches a running application when it restarts. The guide's pages show the same sections
 * (`../sections`).
 */
// `status` is the settings' for every tab; Display reads what the selected Runtime can do.
const props = defineProps<{ adapter: Adapter; status?: Record<string, string> }>()
const { t } = useI18n()
// The window's, not this tab's: a download goes on, and is shown, when the Settings open again.
const fonts = fontsFor(props.adapter)

onMounted(() => {
  void fonts.load()
})
// Emoji show in colour only on a Runtime that draws them, and another may be selected meanwhile.
watch(
  () => props.status?.['runtime.capabilities'],
  () => void fonts.load(),
)
</script>

<template>
  <div class="pa-6">
    <div class="mb-4">
      <ScaleSetting :adapter="adapter" />
    </div>
    <p class="text-body-medium mb-2">{{ t('settings.display.fontsHint') }}</p>
    <FontList :fonts="fonts.state" />
    <FontOffers :fonts="fonts.state" :download="fonts.download" />
  </div>
</template>
