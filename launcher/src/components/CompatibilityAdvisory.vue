<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import type { YalState } from '../composables/yal'

/**
 * Says that the installed version is known not to work with the selected Runtime, while the
 * status says so (`application.compatibility=broken`), with the Compatibility list's advice when it
 * gives one: update yal, switch to the Runtime yal recommends, or wait for a fix.
 */
const props = defineProps<{ yal: YalState }>()
const { t, te } = useI18n()

const advice = computed(() => {
  const key = `status.advisory.${props.yal.status['application.advisory'] ?? ''}`
  return props.yal.status['application.advisory'] && te(key) ? t(key) : ''
})
</script>

<template>
  <v-alert
    type="warning"
    variant="tonal"
    data-testid="compatibility-advisory"
    :data-advisory="yal.status['application.advisory'] ?? ''"
  >
    <div data-testid="compatibility-broken">{{ t('status.broken') }}</div>
    <div v-if="advice" class="mt-1" data-testid="compatibility-advice">{{ advice }}</div>
  </v-alert>
</template>
