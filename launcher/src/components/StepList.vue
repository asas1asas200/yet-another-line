<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { mdiAlertCircle, mdiCheckCircle, mdiCircleOutline } from '@mdi/js'
import type { FlowState, StepView } from '../composables/flow'
import ProgressLine from './ProgressLine.vue'

/**
 * The Provisioning steps of an install or a start, each by name, and the progress of the one
 * under way. Progress that comes before any step, such as waiting for another installation,
 * stands on its own above them. A step's icon says its state to a screen reader, from which Vuetify
 * hides an icon unless `aria-hidden` is given.
 */
const props = defineProps<{ flow: FlowState }>()
const { t, te } = useI18n()

function name(step: StepView): string {
  const key = `steps.${step.id}`
  return te(key) ? t(key) : step.id
}

function stateLabel(step: StepView): string {
  const key = `stepState.${step.state}`
  return te(key) ? t(key) : step.state
}

function icon(step: StepView): { icon: string; color?: string } {
  if (step.state === 'satisfied' || step.state === 'applied') {
    return { icon: mdiCheckCircle, color: 'success' }
  }
  if (step.state === 'failed') return { icon: mdiAlertCircle, color: 'error' }
  return { icon: mdiCircleOutline }
}

const applying = computed(() => props.flow.steps.find((step) => step.state === 'applying'))
</script>

<template>
  <v-list density="compact" class="py-0" data-testid="steps">
    <v-list-item v-if="flow.progress && !applying">
      <ProgressLine :progress="flow.progress" />
    </v-list-item>
    <v-list-item
      v-for="step in flow.steps"
      :key="step.id"
      data-testid="step"
      :data-step="step.id"
      :data-state="step.state"
    >
      <template #prepend>
        <v-progress-circular
          v-if="step.state === 'applying'"
          indeterminate
          size="20"
          width="2"
          class="me-8"
          role="img"
          :aria-label="stateLabel(step)"
        />
        <v-icon
          v-else
          :icon="icon(step).icon"
          :color="icon(step).color"
          role="img"
          aria-hidden="false"
          :aria-label="stateLabel(step)"
        />
      </template>
      <v-list-item-title data-testid="step-name">{{ name(step) }}</v-list-item-title>
      <ProgressLine
        v-if="step.state === 'applying' && flow.progress"
        class="mt-1"
        :progress="flow.progress"
      />
    </v-list-item>
  </v-list>
</template>
