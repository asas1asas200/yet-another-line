<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import type { ProgressView } from '../composables/flow'
import { formatBytes } from '../format/bytes'

/** How far a step has come: real numbers when the record carries them, else an indeterminate bar. */
const props = defineProps<{ progress: ProgressView }>()
const { t, te, locale } = useI18n()

const label = computed(() => {
  const key = `progress.step.${props.progress.step}`
  return te(key) ? t(key) : props.progress.step
})

const percent = computed(() => {
  const { done, total } = props.progress
  if (done === undefined || !total) return undefined
  return Math.min(100, (done / total) * 100)
})

const numbers = computed(() => {
  const { done, total } = props.progress
  if (done === undefined) return ''
  const shown = formatBytes(done, locale.value)
  if (!total) return done > 0 ? shown : ''
  return t('progress.of', { done: shown, total: formatBytes(total, locale.value) })
})
</script>

<template>
  <div
    data-testid="progress"
    :data-step="progress.step"
    :data-done="progress.done"
    :data-total="progress.total"
    :data-indeterminate="percent === undefined ? 'yes' : 'no'"
  >
    <div class="d-flex justify-space-between ga-2 text-body-small">
      <span data-testid="progress-label">{{ label }}</span>
      <span data-testid="progress-numbers">{{ numbers }}</span>
    </div>
    <v-progress-linear
      :model-value="percent ?? 0"
      :indeterminate="percent === undefined"
      rounded
      height="6"
    />
  </div>
</template>
