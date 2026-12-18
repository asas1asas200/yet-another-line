<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { mdiAlertCircleOutline } from '@mdi/js'
import type { YaLineError } from '../adapter/records'

/**
 * A failure ya-line reported: its translated message and remedy, its code and its details, and what
 * the slot holds, such as a retry.
 */
const props = defineProps<{ error: YaLineError; testid: string }>()
const { t, te } = useI18n()

const message = computed(() => {
  const key = `error.codes.${props.error.code}.message`
  return te(key) ? t(key) : props.error.message
})

const remedy = computed(() => {
  const key = `error.codes.${props.error.code}.remedy`
  return te(key) ? t(key) : ''
})
</script>

<template>
  <v-alert
    type="error"
    variant="tonal"
    :icon="mdiAlertCircleOutline"
    :data-testid="testid"
    :data-code="error.code"
  >
    <div data-testid="error-message">{{ message }}</div>
    <div v-if="remedy" class="mt-1" data-testid="error-remedy">{{ remedy }}</div>
    <div v-if="error.reason" class="text-body-small mt-2" data-testid="error-reason">
      {{ t('error.details', { reason: error.reason }) }}
    </div>
    <div class="text-body-small mt-2" data-testid="error-code">
      {{ t('error.code', { code: error.code }) }}
    </div>
    <div v-if="$slots.default" class="mt-3">
      <slot />
    </div>
  </v-alert>
</template>
