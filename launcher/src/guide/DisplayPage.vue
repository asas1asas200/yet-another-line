<script setup lang="ts">
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { mdiPencilOutline } from '@mdi/js'
import type { Adapter } from '../adapter/types'
import ScaleSetting from '../settings/sections/ScaleSetting.vue'

/** Display: the scale the application will draw at, as `ya-line scale` reports it, with Change. */
defineProps<{ adapter: Adapter }>()
const { t } = useI18n()
const changing = ref(false)
</script>

<template>
  <div data-testid="guide-display">
    <ScaleSetting :adapter="adapter" :summary="!changing" />
    <v-btn
      v-if="!changing"
      class="mt-2"
      variant="tonal"
      :prepend-icon="mdiPencilOutline"
      data-testid="guide-change-scale"
      @click="changing = true"
    >
      {{ t('guide.change') }}
    </v-btn>
  </div>
</template>
