<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import type { Activity, FlowState } from '../composables/flow'

/**
 * Says that settings changed while the application ran take effect once it restarts, and offers to
 * restart it (`ya-line restart`), which ends it, a call included, and starts it again. It shows at
 * the top of the settings and in the main view while such a change waits
 * (`composables/setting.ts`), and the per-setting captions say which. The restart waits while
 * another action is under way, and while `held` says why, as while a reset runs.
 */
const props = defineProps<{ flow: FlowState; held?: string }>()
const emit = defineEmits<{ run: [activity: Activity] }>()
const { t } = useI18n()

const otherAction = computed(() =>
  (Object.keys(props.flow.busy) as Activity[]).some(
    (a) => a !== 'restartApplication' && props.flow.busy[a],
  ),
)
const why = computed(() => {
  if (props.flow.busy.restartApplication || otherAction.value) return t('action.why.wait')
  return props.held ?? ''
})
</script>

<template>
  <v-alert type="info" variant="tonal" data-testid="restart-notice">
    <div data-testid="restart-notice-text">{{ t('settings.restartNotice') }}</div>
    <v-tooltip :disabled="!why" location="top" :text="why">
      <template #activator="{ props: tooltip }">
        <span v-bind="tooltip" class="d-inline-block mt-3" data-testid="restart-application-area">
          <v-btn
            color="warning"
            variant="tonal"
            :loading="flow.busy.restartApplication"
            :disabled="flow.busy.restartApplication || otherAction || !!held"
            data-testid="restart-application"
            @click="emit('run', 'restartApplication')"
          >
            {{
              flow.busy.restartApplication
                ? t('action.restartingApplication')
                : t('action.restartApplication')
            }}
          </v-btn>
        </span>
      </template>
    </v-tooltip>
  </v-alert>
</template>
