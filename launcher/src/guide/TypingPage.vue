<script setup lang="ts">
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { mdiPencilOutline } from '@mdi/js'
import type { Adapter } from '../adapter/types'
import InputSettings from '../settings/sections/InputSettings.vue'

/**
 * Typing: the input method the desktop runs and what Wine will use, as `ya-line input` reports it,
 * with Change for the Input tab's two choices. /
 */
defineProps<{ adapter: Adapter }>()
const { t } = useI18n()
const changing = ref(false)
</script>

<template>
  <div data-testid="guide-typing">
    <InputSettings :adapter="adapter" :summary="!changing" />
    <v-btn
      v-if="!changing"
      class="mt-2"
      variant="text"
      :prepend-icon="mdiPencilOutline"
      data-testid="guide-change-input"
      @click="changing = true"
    >
      {{ t('guide.change') }}
    </v-btn>
  </div>
</template>
