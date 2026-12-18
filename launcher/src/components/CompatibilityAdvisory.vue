<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import type { YaLineState } from '../composables/ya-line'

/**
 * Says that the installed version is known not to work with the selected Runtime, while the
 * status says so (`application.compatibility=broken`), with the Compatibility list's advice when it
 * gives one: update ya-line, switch to the Runtime ya-line recommends, or wait for a fix.
 */
const props = defineProps<{ yaLine: YaLineState }>()
const { t, te } = useI18n()

const advice = computed(() => {
  const key = `status.advisory.${props.yaLine.status['application.advisory'] ?? ''}`
  return props.yaLine.status['application.advisory'] && te(key) ? t(key) : ''
})
</script>

<template>
  <v-alert
    type="warning"
    variant="tonal"
    data-testid="compatibility-advisory"
    :data-advisory="yaLine.status['application.advisory'] ?? ''"
  >
    <div data-testid="compatibility-broken">{{ t('status.broken') }}</div>
    <div v-if="advice" class="mt-1" data-testid="compatibility-advice">{{ advice }}</div>
  </v-alert>
</template>
