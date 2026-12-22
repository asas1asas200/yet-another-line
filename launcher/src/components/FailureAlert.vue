<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { mdiAlertCircleOutline } from '@mdi/js'
import type { Failure } from '../composables/flow'
import ErrorAlert from './ErrorAlert.vue'
import RetryButton from './RetryButton.vue'

/**
 * The failure of an action, with a retry that runs the same command again, and waits while `held`
 * says why, as while a reset runs.
 */
defineProps<{ failure: Failure; held: string }>()
const emit = defineEmits<{ retry: [] }>()
const { t } = useI18n()
</script>

<template>
  <ErrorAlert
    v-if="failure.error"
    :error="failure.error"
    testid="action-error"
    :data-activity="failure.activity"
  >
    <RetryButton :held="held" @press="emit('retry')" />
  </ErrorAlert>
  <v-alert
    v-else
    type="error"
    variant="tonal"
    :icon="mdiAlertCircleOutline"
    data-testid="action-error"
    :data-activity="failure.activity"
  >
    <div data-testid="error-message">
      {{
        failure.exitCode === null
          ? t('error.noYaLine')
          : t('error.ended', { status: failure.exitCode })
      }}
    </div>
    <div class="mt-3">
      <RetryButton :held="held" @press="emit('retry')" />
    </div>
  </v-alert>
</template>
