<script setup lang="ts">
import { computed, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { mdiAlertCircleOutline } from '@mdi/js'
import type { Adapter } from '../adapter/types'
import type { Activity, FlowState } from '../composables/flow'
import { answerOf, noticeFor } from '../composables/notice'
import { resetFor } from '../composables/reset'
import { anyAwaitsRestart } from '../composables/setting'
import type { YaLineState } from '../composables/ya-line'
import ActionBar from './ActionBar.vue'
import CompatibilityAdvisory from './CompatibilityAdvisory.vue'
import ErrorAlert from './ErrorAlert.vue'
import FailureAlert from './FailureAlert.vue'
import FirstRunNotice from './FirstRunNotice.vue'
import RestartNotice from './RestartNotice.vue'
import RuntimeUpdateNotice from './RuntimeUpdateNotice.vue'
import UpdateNotice from './UpdateNotice.vue'
import StatusSummary from './StatusSummary.vue'
import StepList from './StepList.vue'
import SupervisorNotice from './SupervisorNotice.vue'

/**
 * The main view: the status summary, the first-run notice while the status says it is not
 * acknowledged, the
 * Compatibility list's advice for a version known not to work, the news of a newer ya-line, the
 * Runtime the Compatibility list recommends in place of the one in use, the restart notice while settings changed as the application ran wait for its restart, the
 * steps of an installation under way, what failed, and the actions. Until the language is settled
 * it shows only that it is loading, so that nothing appears in another language first; while the
 * window does not yet know whether the installation guide shows instead (`waiting`), it offers no
 * action, so that Install does not show before the guide.
 */
const props = defineProps<{
  yaLine: YaLineState
  flow: FlowState
  settled: boolean
  waiting?: boolean
  adapter?: Adapter | null
}>()
const emit = defineEmits<{ run: [activity: Activity] }>()
const { t } = useI18n()

/** Why the actions wait: a reset of the Settings' Maintenance runs; '' when none does. */
const held = computed(() =>
  props.adapter && resetFor(props.adapter).state.running ? t('action.why.reset') : '',
)

/** An install refused for the notice is no failure to show beside it, nor to try again. */
const NOTICE_REFUSED = 'notice/unacknowledged'
/** The first-run notice, once there is a ya-line. */
const notice = computed(() => (props.adapter ? noticeFor(props.adapter) : null))
/** Whether the notice is acknowledged, as the status says, for the actions that install. */
const noticeAnswer = computed(() =>
  notice.value ? answerOf(props.yaLine.status, notice.value.state.confirmed) : 'checking',
)
// The status's word on the notice stands once it changes, and once an install was refused for it.
watch(
  () => props.yaLine.status.notice,
  () => notice.value?.settle(),
)
watch(
  () => props.flow.failure?.error?.code,
  (code) => {
    if (code === NOTICE_REFUSED) notice.value?.settle()
  },
)
/** The failure shown, with its retry: not an install refused for the notice, which is shown. */
const shownFailure = computed(() =>
  props.flow.failure?.error?.code === NOTICE_REFUSED ? null : props.flow.failure,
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
        <StatusSummary :ya-line="yaLine" />
        <FirstRunNotice
          v-if="notice && noticeAnswer === 'no' && !yaLine.unavailable && !yaLine.lost"
          class="mt-4"
          :notice="notice"
        />
        <CompatibilityAdvisory
          v-if="!yaLine.lost && yaLine.status['application.compatibility'] === 'broken'"
          class="mt-4"
          :ya-line="yaLine"
        />
        <UpdateNotice
          v-if="!yaLine.lost && yaLine.status['ya-line.newer'] === 'yes'"
          class="mt-4"
          :ya-line="yaLine"
          :adapter="adapter ?? null"
        />
        <RuntimeUpdateNotice
          v-if="!yaLine.lost && yaLine.status['runtime.update']"
          class="mt-4"
          :ya-line="yaLine"
          :adapter="adapter ?? null"
        />
        <SupervisorNotice
          v-if="!yaLine.lost && yaLine.status['supervisor.current'] === 'no'"
          class="mt-4"
          :ya-line="yaLine"
          :flow="flow"
          :held="held"
          @run="(a) => emit('run', a)"
        />
        <RestartNotice
          v-if="!yaLine.lost && yaLine.status.state === 'running' && anyAwaitsRestart()"
          class="mt-4"
          :flow="flow"
          :held="held"
          @run="(a) => emit('run', a)"
        />
        <div v-if="yaLine.lost" class="text-body-small mt-2" data-testid="status-lost">
          {{ t('status.lost') }}
        </div>
        <v-alert
          v-if="yaLine.unavailable"
          class="mt-4"
          type="error"
          variant="tonal"
          :icon="mdiAlertCircleOutline"
          data-testid="status-unavailable"
        >
          {{ t('error.noYaLine') }}
        </v-alert>
        <ErrorAlert
          v-else-if="yaLine.error"
          class="mt-4"
          :error="yaLine.error"
          testid="status-error"
        />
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
          v-if="shownFailure"
          class="mt-4"
          :failure="shownFailure"
          :held="held"
          @retry="emit('run', shownFailure.activity)"
        />
        <ErrorAlert
          v-if="yaLine.failure"
          class="mt-4"
          :error="yaLine.failure"
          testid="command-error"
        />
      </template>
    </v-card-text>
    <v-card-actions class="px-4 pb-4">
      <ActionBar
        :ya-line="yaLine"
        :flow="flow"
        :settled="settled && !waiting"
        :held="held"
        :notice="noticeAnswer"
        @run="(a) => emit('run', a)"
      />
    </v-card-actions>
  </v-card>
</template>
