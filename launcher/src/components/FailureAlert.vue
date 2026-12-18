<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { mdiAlertCircleOutline } from '@mdi/js'
import type { Failure } from '../composables/flow'
import ErrorAlert from './ErrorAlert.vue'

/** The failure of an action, with a retry that runs the same command again. */
defineProps<{ failure: Failure }>()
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
    <v-btn color="primary" variant="tonal" data-testid="retry" @click="emit('retry')">
      {{ t('action.retry') }}
    </v-btn>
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
      <v-btn color="primary" variant="tonal" data-testid="retry" @click="emit('retry')">
        {{ t('action.retry') }}
      </v-btn>
    </div>
  </v-alert>
</template>
