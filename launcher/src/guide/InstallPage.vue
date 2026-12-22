<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { mdiCheckCircle } from '@mdi/js'
import FailureAlert from '../components/FailureAlert.vue'
import StepList from '../components/StepList.vue'
import type { FlowState } from '../composables/flow'

/**
 * Installing: the main view's installation, unchanged: `ya-line provision`'s steps, the progress of
 * the one under way with its numbers, and what failed with Try again, which goes on from the step
 * that failed. An installation another ya-line runs is waited for; one that did not finish says so,
 * and the guide's Continue starts it again; nothing starts by itself when the page opens. Try again
 * waits while `held` says why.
 */
const props = defineProps<{
  flow: FlowState
  status: Record<string, string>
  installed: boolean
  held: string
}>()
const emit = defineEmits<{ retry: [] }>()
const { t } = useI18n()

const busy = computed(() => props.flow.busy.install)
const failure = computed(() =>
  props.flow.failure?.activity === 'install' ? props.flow.failure : null,
)
/** Another ya-line installs, which this window waits for. */
const elsewhere = computed(() => !busy.value && props.status.state === 'provisioning')
</script>

<template>
  <div data-testid="guide-install">
    <p v-if="installed && !busy" class="text-body-medium" data-testid="guide-installed">
      <v-icon :icon="mdiCheckCircle" color="success" size="small" class="me-1" />
      {{ t('guide.install.installed') }}
    </p>
    <template v-else>
      <div v-if="elsewhere" class="mb-2" data-testid="guide-install-elsewhere">
        <p class="text-body-medium mb-2">{{ t('action.why.provisioning') }}</p>
        <v-progress-linear indeterminate rounded height="6" />
      </div>
      <p
        v-else-if="!busy && !failure"
        class="text-body-medium"
        data-testid="guide-install-interrupted"
      >
        {{ t('guide.install.interrupted') }}
      </p>
      <StepList v-if="flow.steps.length > 0 || flow.progress" :flow="flow" />
      <FailureAlert
        v-if="failure"
        class="mt-4"
        :failure="failure"
        :held="held"
        @retry="emit('retry')"
      />
    </template>
  </div>
</template>
