<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  mdiAlertCircleOutline,
  mdiCheckCircle,
  mdiCircleOutline,
  mdiHelpCircleOutline,
} from '@mdi/js'
import type { YalState } from '../composables/yal'
import ErrorAlert from './ErrorAlert.vue'

const props = defineProps<{ yal: YalState; settled: boolean }>()
const { t } = useI18n()

const KNOWN_STATES = ['not-installed', 'stopped', 'running']

const state = computed(() => {
  const value = props.yal.status.state
  return value && KNOWN_STATES.includes(value) ? value : 'unknown'
})

const stateIcon = computed(() => {
  if (state.value === 'running') return mdiCheckCircle
  if (state.value === 'unknown') return mdiHelpCircleOutline
  return mdiCircleOutline
})

const stateColor = computed(() => (state.value === 'running' ? 'success' : undefined))
</script>

<template>
  <v-card border flat>
    <v-card-item>
      <v-card-title>{{ t('status.title') }}</v-card-title>
    </v-card-item>
    <v-card-text>
      <div
        v-if="yal.loading || !settled"
        class="d-flex align-center ga-3"
        data-testid="status-loading"
      >
        <v-progress-circular indeterminate size="20" width="2" />
        <span>{{ t('status.loading') }}</span>
      </div>
      <v-alert
        v-else-if="yal.unavailable"
        type="error"
        variant="tonal"
        :icon="mdiAlertCircleOutline"
        data-testid="status-unavailable"
      >
        {{ t('error.noYal') }}
      </v-alert>
      <ErrorAlert v-else-if="yal.error" :error="yal.error" testid="status-error" />
      <template v-else>
        <div
          class="d-flex align-center ga-3 text-body-1"
          data-testid="status-state"
          :data-state="state"
        >
          <v-icon :icon="stateIcon" :color="stateColor" />
          <span>{{ t(`status.state.${state}`) }}</span>
        </div>
        <div v-if="yal.lost" class="text-caption mt-2" data-testid="status-lost">
          {{ t('status.lost') }}
        </div>
      </template>
      <ErrorAlert
        v-if="settled && yal.failure"
        class="mt-4"
        :error="yal.failure"
        testid="command-error"
      />
    </v-card-text>
  </v-card>
</template>
