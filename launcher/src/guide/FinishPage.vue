<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { mdiCheckCircle } from '@mdi/js'
import FailureAlert from '../components/FailureAlert.vue'
import StepList from '../components/StepList.vue'
import type { FlowState } from '../composables/flow'

/**
 * Done: the application is installed. The guide's Start LINE runs `ya-line start`, then the window
 * shows the main view; a start that fails says why, with Try again, which waits while `held` says
 * why.
 */
const props = defineProps<{ flow: FlowState; held: string }>()
const emit = defineEmits<{ retry: [] }>()
const { t } = useI18n()
const failure = computed(() =>
  props.flow.failure?.activity === 'start' ? props.flow.failure : null,
)
</script>

<template>
  <div data-testid="guide-finish">
    <p class="text-body-medium" data-testid="guide-finished">
      <v-icon :icon="mdiCheckCircle" color="success" size="small" class="me-1" />
      {{ t('guide.finish.text') }}
    </p>
    <StepList
      v-if="
        flow.busy.start && (flow.steps.some((step) => step.state !== 'satisfied') || flow.progress)
      "
      class="mt-2"
      :flow="flow"
    />
    <FailureAlert
      v-if="failure"
      class="mt-4"
      :failure="failure"
      :held="held"
      @retry="emit('retry')"
    />
  </div>
</template>
