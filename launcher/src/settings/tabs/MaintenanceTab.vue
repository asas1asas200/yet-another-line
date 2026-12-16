<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import type { Adapter } from '../../adapter/types'
import ProgressLine from '../../components/ProgressLine.vue'
import { failureText } from '../../composables/failureText'
import { resetFor, type ResetLevel } from '../../composables/reset'
import { runtimesFor } from '../../composables/runtime'

/**
 * Maintenance: the three reset levels (`docs/reset.md`), each with one sentence on what it keeps
 * and removes and a button; while the application may run, each button stops it first and says
 * so. Wipe asks a second time, explicitly, and asks whether the settings go too. A reset is the
 * window's, not this tab's: it goes on, and is shown, when the Settings are closed and opened again.
 */
const props = defineProps<{ adapter: Adapter; status?: Record<string, string> }>()
const { t, te } = useI18n()
const reset = resetFor(props.adapter)
const runtimes = runtimesFor(props.adapter)

const LEVELS: ResetLevel[] = ['repair', 'reinstall', 'wipe']

/** Whether the application runs, as the status says. */
const runs = computed(() => props.status?.state === 'running')

/**
 * Whether a reset stops the application first: whenever the status does not say it is stopped or
 * not installed, as it may run then, and a reset that did not ask to stop it would be refused.
 */
const stopFirst = computed(() => !['stopped', 'not-installed'].includes(props.status?.state ?? ''))

/** Why the buttons cannot be used now, or '' when they can. */
const busy = computed(() => {
  if (reset.state.running) return t('settings.maintenance.working')
  if (runtimes.state.busy) return t('settings.maintenance.waitRuntime')
  if (props.status?.state === 'provisioning') return t('settings.maintenance.waitInstall')
  return ''
})

const failure = computed(() => (reset.state.failure ? failureText(reset.state.failure, t, te) : ''))

const confirming = ref(false)
const alsoSettings = ref(false)

function label(level: ResetLevel): string {
  return t(`settings.maintenance.${level}.${stopFirst.value ? 'stopButton' : 'button'}`)
}

async function press(level: ResetLevel): Promise<void> {
  if (level === 'wipe') {
    alsoSettings.value = false
    confirming.value = true
    return
  }
  await reset.run(level, stopFirst.value)
}

async function wipe(): Promise<void> {
  confirming.value = false
  await reset.run('wipe', stopFirst.value, alsoSettings.value)
}
</script>

<template>
  <div class="pa-6">
    <v-alert
      v-if="failure"
      type="error"
      variant="tonal"
      density="compact"
      class="mb-4"
      data-testid="reset-failure"
    >
      {{ failure }}
    </v-alert>
    <v-alert
      v-if="reset.state.done"
      type="success"
      variant="tonal"
      density="compact"
      class="mb-4"
      data-testid="reset-done"
    >
      {{ t(`settings.maintenance.${reset.state.done}.done`) }}
    </v-alert>
    <p v-if="runs" class="text-body-medium mb-4" data-testid="reset-runs">
      {{ t('settings.maintenance.runs') }}
    </p>

    <div
      v-for="level in LEVELS"
      :key="level"
      class="d-flex align-center mb-4"
      style="gap: 16px"
      :data-testid="`reset-${level}`"
    >
      <div class="flex-grow-1">
        <div class="text-title-small">{{ t(`settings.maintenance.${level}.title`) }}</div>
        <div class="text-body-medium" :data-testid="`reset-${level}-text`">
          {{ t(`settings.maintenance.${level}.text`) }}
        </div>
      </div>
      <v-tooltip :text="busy" :disabled="!busy" location="bottom">
        <template #activator="{ props: activator }">
          <span v-bind="activator" :data-testid="`reset-${level}-area`">
            <v-btn
              color="primary"
              variant="tonal"
              :disabled="!!busy"
              :data-testid="`reset-${level}-button`"
              @click="press(level)"
            >
              {{ label(level) }}
            </v-btn>
          </span>
        </template>
      </v-tooltip>
    </div>
    <ProgressLine v-if="reset.state.progress" :progress="reset.state.progress" class="mt-2" />
    <v-progress-linear
      v-else-if="reset.state.running"
      indeterminate
      class="mt-2"
      data-testid="reset-working"
    />

    <v-dialog v-model="confirming" max-width="520" data-testid="wipe-confirm">
      <v-card>
        <v-card-title>{{ t('settings.maintenance.confirm.title') }}</v-card-title>
        <v-card-text>
          <p class="text-body-medium mb-2" data-testid="wipe-confirm-text">
            {{ t('settings.maintenance.confirm.text') }}
          </p>
          <v-checkbox
            v-model="alsoSettings"
            :label="t('settings.maintenance.confirm.settings')"
            density="compact"
            hide-details
            data-testid="wipe-settings"
          />
        </v-card-text>
        <v-card-actions>
          <v-spacer />
          <v-btn data-testid="wipe-cancel" @click="confirming = false">
            {{ t('settings.maintenance.confirm.cancel') }}
          </v-btn>
          <v-btn color="primary" variant="flat" data-testid="wipe-confirmed" @click="wipe">
            {{ t(`settings.maintenance.confirm.${alsoSettings ? 'buttonAll' : 'buttonKeep'}`) }}
          </v-btn>
        </v-card-actions>
      </v-card>
    </v-dialog>
  </div>
</template>
