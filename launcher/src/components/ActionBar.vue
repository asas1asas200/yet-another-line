<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import type { Activity, FlowState } from '../composables/flow'
import type { NoticeAnswer } from '../composables/notice'
import type { YaLineState } from '../composables/ya-line'

/**
 * The one primary action that follows the state (Install, Start, Show), and Stop beside Show
 * while a Session runs. A button that cannot be used stays in place, disabled, and says why.
 * `held` says why every action waits, as while a reset runs; '' when nothing holds them.
 * `notice` is whether the first-run notice is acknowledged: Install and Start, which install what
 * is missing, wait for it.
 */
const props = withDefaults(
  defineProps<{
    yaLine: YaLineState
    flow: FlowState
    settled: boolean
    held?: string
    notice?: NoticeAnswer
  }>(),
  { held: '', notice: 'yes' },
)
const emit = defineEmits<{ run: [activity: Activity] }>()
const { t } = useI18n()

interface Button {
  /** The action it runs; `none` when no action is known to fit the state. */
  action: Activity | 'none'
  label: string
  loading: boolean
  disabled: boolean
  /** Why it is disabled; empty when it is not. */
  why: string
}

/** The window is still finding out the state, or finding it out again after the stream ended. */
const checking = computed(() => props.yaLine.loading || !props.settled || props.yaLine.lost)

/** A button whose action is under way: it says so, and waits for its end. */
function busy(action: Activity, label: string): Button {
  return { action, label, loading: true, disabled: true, why: t('action.why.wait') }
}

/** A button for a state no action is known to fit: it shows no action's name. */
function none(label: string, loading: boolean, why: string): Button {
  return { action: 'none', label, loading, disabled: true, why }
}

function enabled(action: Activity, label: string, disabled = false): Button {
  return { action, label, loading: false, disabled, why: disabled ? t('action.why.wait') : '' }
}

/**
 * A button for an action that installs what is missing first: while the first-run notice is not
 * acknowledged it waits for that, and says why; while that is not known yet it is still loading.
 */
function installing(action: Activity, label: string, disabled = false): Button {
  if (props.notice === 'checking') return none(t('status.loading'), true, t('action.why.checking'))
  if (props.notice === 'no')
    return { action, label, loading: false, disabled: true, why: t('action.why.notice') }
  return enabled(action, label, disabled)
}

/** A button as `held` leaves it: one that could be used waits, and says why. */
function hold(button: Button): Button {
  if (!props.held || button.loading || button.disabled) return button
  return { ...button, disabled: true, why: props.held }
}

const primary = computed<Button>(() => hold(primaryButton()))

function primaryButton(): Button {
  const flow = props.flow.busy
  const state = props.yaLine.status.state
  if (flow.install) return busy('install', t('action.installing'))
  if (flow.start) return busy('start', t('action.starting'))
  if (checking.value) return none(t('status.loading'), true, t('action.why.checking'))
  if (props.yaLine.unavailable)
    return none(t('status.state.unknown'), false, t('action.why.noYaLine'))
  if (state === 'not-installed') return installing('install', t('action.install'))
  if (state === 'provisioning') {
    const button = busy('install', t('action.installing'))
    return { ...button, why: t('action.why.provisioning') }
  }
  if (state === 'stopped')
    return installing('start', t('action.start'), flow.stop || flow.restartApplication)
  if (state === 'running') {
    if (flow.show) return busy('show', t('action.showing'))
    return enabled('show', t('action.show'), flow.stop || flow.restart || flow.restartApplication)
  }
  return none(t('status.state.unknown'), false, t('action.why.unknown'))
}

const stop = computed<Button | null>(() => {
  const flow = props.flow.busy
  if (flow.stop) return busy('stop', t('action.stopping'))
  if (checking.value || props.yaLine.status.state !== 'running') return null
  return hold(
    enabled('stop', t('action.stop'), flow.install || flow.restart || flow.restartApplication),
  )
})

function press(button: Button): void {
  if (button.action !== 'none' && !button.disabled) emit('run', button.action)
}
</script>

<template>
  <div class="d-flex flex-wrap ga-3">
    <v-tooltip :disabled="!primary.why" location="top" :text="primary.why">
      <template #activator="{ props: tooltip }">
        <span v-bind="tooltip" data-testid="action-primary-area">
          <v-btn
            color="primary"
            variant="tonal"
            size="large"
            min-width="140"
            data-testid="action-primary"
            :data-action="primary.action"
            :data-loading="primary.loading ? 'yes' : 'no'"
            :disabled="primary.disabled"
            :aria-label="primary.label"
            @click="press(primary)"
          >
            <v-progress-circular
              v-if="primary.loading"
              indeterminate
              size="18"
              width="2"
              class="me-2"
            />
            {{ primary.label }}
          </v-btn>
        </span>
      </template>
    </v-tooltip>
    <v-tooltip v-if="stop" :disabled="!stop.why" location="top" :text="stop.why">
      <template #activator="{ props: tooltip }">
        <span v-bind="tooltip" data-testid="action-stop-area">
          <v-btn
            color="warning"
            variant="tonal"
            size="large"
            min-width="140"
            data-testid="action-stop"
            :data-loading="stop.loading ? 'yes' : 'no'"
            :disabled="stop.disabled"
            :aria-label="stop.label"
            @click="press(stop)"
          >
            <v-progress-circular
              v-if="stop.loading"
              indeterminate
              size="18"
              width="2"
              class="me-2"
            />
            {{ stop.label }}
          </v-btn>
        </span>
      </template>
    </v-tooltip>
  </div>
</template>
