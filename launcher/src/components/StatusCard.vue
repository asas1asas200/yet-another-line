<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { mdiAlertCircleOutline } from '@mdi/js'
import type { Adapter } from '../adapter/types'
import type { Activity, FlowState } from '../composables/flow'
import { resetFor } from '../composables/reset'
import type { YalState } from '../composables/yal'
import ActionBar from './ActionBar.vue'
import CompatibilityAdvisory from './CompatibilityAdvisory.vue'
import ErrorAlert from './ErrorAlert.vue'
import FailureAlert from './FailureAlert.vue'
import NewerYalNotice from './NewerYalNotice.vue'
import StatusSummary from './StatusSummary.vue'
import StepList from './StepList.vue'
import SupervisorNotice from './SupervisorNotice.vue'

/**
 * The main view: the status summary, the Compatibility list's advice for a version known not to
 * work and its news of a newer yal, the steps of an installation under way, what failed, and the
 * actions. Until the language is settled it shows only that it is loading, so that nothing
 * appears in another language first.
 */
const props = defineProps<{
  yal: YalState
  flow: FlowState
  settled: boolean
  adapter?: Adapter | null
}>()
const emit = defineEmits<{ run: [activity: Activity] }>()
const { t } = useI18n()

/** Why the actions wait: a reset of the Settings' Maintenance runs; '' when none does. */
const held = computed(() =>
  props.adapter && resetFor(props.adapter).state.running ? t('action.why.reset') : '',
)

/** Steps are worth showing while something is done or failed, not for a run of checks alone. */
const showSteps = computed(
  () => props.flow.progress !== null || props.flow.steps.some((step) => step.state !== 'satisfied'),
)
</script>

<template>
  <v-card border flat>
    <v-card-item>
      <v-card-title>{{ t('status.title') }}</v-card-title>
    </v-card-item>
    <v-card-text>
      <div v-if="!settled" class="d-flex align-center ga-3" data-testid="status-loading">
        <v-progress-circular indeterminate size="20" width="2" />
        <span>{{ t('status.loading') }}</span>
      </div>
      <template v-else>
        <StatusSummary :yal="yal" />
        <CompatibilityAdvisory
          v-if="!yal.lost && yal.status['application.compatibility'] === 'broken'"
          class="mt-4"
          :yal="yal"
        />
        <NewerYalNotice
          v-if="!yal.lost && yal.status['yal.newer'] === 'yes'"
          class="mt-4"
          :yal="yal"
          :adapter="adapter ?? null"
        />
        <SupervisorNotice
          v-if="!yal.lost && yal.status['supervisor.current'] === 'no'"
          class="mt-4"
          :yal="yal"
          :flow="flow"
          :held="held"
          @run="(a) => emit('run', a)"
        />
        <div v-if="yal.lost" class="text-body-small mt-2" data-testid="status-lost">
          {{ t('status.lost') }}
        </div>
        <v-alert
          v-if="yal.unavailable"
          class="mt-4"
          type="error"
          variant="tonal"
          :icon="mdiAlertCircleOutline"
          data-testid="status-unavailable"
        >
          {{ t('error.noYal') }}
        </v-alert>
        <ErrorAlert v-else-if="yal.error" class="mt-4" :error="yal.error" testid="status-error" />
        <StepList v-if="showSteps" class="mt-4" :flow="flow" />
        <div
          v-if="flow.busy.stop && flow.stopLevel"
          class="mt-4"
          data-testid="stop-level"
          :data-level="flow.stopLevel"
        >
          <div class="text-body-small">{{ t(`stop.${flow.stopLevel}`) }}</div>
          <v-progress-linear indeterminate rounded height="6" />
        </div>
        <FailureAlert
          v-if="flow.failure"
          class="mt-4"
          :failure="flow.failure"
          @retry="emit('run', flow.failure.activity)"
        />
        <ErrorAlert v-if="yal.failure" class="mt-4" :error="yal.failure" testid="command-error" />
      </template>
    </v-card-text>
    <v-card-actions class="px-4 pb-4">
      <ActionBar
        :yal="yal"
        :flow="flow"
        :settled="settled"
        :held="held"
        @run="(a) => emit('run', a)"
      />
    </v-card-actions>
  </v-card>
</template>
