<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import type { Activity, FlowState } from '../composables/flow'
import type { YaLineState } from '../composables/ya-line'

/**
 * Says that a Supervisor of another version of ya-line looks after the running application, as
 * after the AppImage was replaced while it ran, and offers to restart it (docs/appimage.md). The
 * restart leaves the application running; it waits while another action is under way. /
 */
const props = defineProps<{ yaLine: YaLineState; flow: FlowState; held?: string }>()
const emit = defineEmits<{ run: [activity: Activity] }>()
const { t } = useI18n()

const version = computed(() => props.yaLine.status['supervisor.version'] ?? '')
const otherAction = computed(() =>
  (Object.keys(props.flow.busy) as Activity[]).some((a) => a !== 'restart' && props.flow.busy[a]),
)
const why = computed(() => {
  if (props.flow.busy.restart || otherAction.value) return t('action.why.wait')
  return props.held ?? ''
})
</script>

<template>
  <v-alert type="info" variant="tonal" data-testid="supervisor-other">
    <div data-testid="supervisor-other-text">
      {{ version ? t('supervisor.other', { version }) : t('supervisor.otherUnnamed') }}
    </div>
    <v-tooltip :disabled="!why" location="top" :text="why">
      <template #activator="{ props: tooltip }">
        <span v-bind="tooltip" class="d-inline-block mt-3" data-testid="supervisor-restart-area">
          <v-btn
            color="primary"
            variant="tonal"
            :loading="flow.busy.restart"
            :disabled="flow.busy.restart || otherAction || !!held"
            data-testid="supervisor-restart"
            @click="emit('run', 'restart')"
          >
            {{ flow.busy.restart ? t('action.restarting') : t('action.restart') }}
          </v-btn>
        </span>
      </template>
    </v-tooltip>
  </v-alert>
</template>
