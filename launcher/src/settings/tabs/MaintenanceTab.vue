<script setup lang="ts">
import { mdiContentCopy, mdiContentSaveOutline, mdiFolderOpenOutline } from '@mdi/js'
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import type { Adapter } from '../../adapter/types'
import ProgressLine from '../../components/ProgressLine.vue'
import { failureText } from '../../composables/failureText'
import { answerOf, noticeFor } from '../../composables/notice'
import { reportFor } from '../../composables/report'
import { resetFor, type ResetLevel } from '../../composables/reset'
import { runtimesFor } from '../../composables/runtime'

/**
 * Maintenance: the three reset levels (`docs/reset.md`), each with one sentence on what it keeps
 * and removes and a button; while the application may run, each button stops it first and says
 * so. Wipe asks a second time, explicitly, and asks whether the settings go too. A reset is the
 * window's, not this tab's: it goes on, and is shown, when the Settings are closed and opened again.
 * Below, the Diagnostic report (`docs/report.md`): built, then shown, and only then copied or saved,
 * exactly as shown; and the folder of the logs, opened by ya-line.
 */
const props = defineProps<{ adapter: Adapter; status?: Record<string, string> }>()
const { t, te } = useI18n()
const reset = resetFor(props.adapter)
const runtimes = runtimesFor(props.adapter)
const report = reportFor(props.adapter)

/** Why Copy and Save cannot be used now: the report is read before anything is done with it. */
const unread = computed(() => {
  if (report.state.building) return t('settings.maintenance.report.building')
  return report.state.text === null ? t('settings.maintenance.report.readFirst') : ''
})

/** Why the report and the logs' folder wait: a reset changes what they would show. */
const resetting = computed(() => (reset.state.running ? t('action.why.reset') : ''))
const reportFailure = computed(() =>
  report.state.failure ? failureText(report.state.failure, t, te) : '',
)
const openFailure = computed(() =>
  report.state.openFailure ? failureText(report.state.openFailure, t, te) : '',
)

async function saveReport(): Promise<void> {
  await report.save({
    title: t('settings.maintenance.report.saveTitle'),
    accept: t('settings.maintenance.report.saveAccept'),
    cancel: t('settings.maintenance.report.saveCancel'),
    name: t('settings.maintenance.report.fileName'),
  })
}

const LEVELS: ResetLevel[] = ['repair', 'reinstall', 'wipe']

/**
 * Each level's colour says what its press does (docs/ui-guidelines.md): Repair applies the steps
 * again, Reinstall replaces the program files, Wipe removes everything, after its own dialog.
 */
const COLOURS: Record<ResetLevel, string> = {
  repair: 'primary',
  reinstall: 'warning',
  wipe: 'error',
}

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

const notice = noticeFor(props.adapter)
/** Why Repair and Reinstall, which install, wait: the first-run notice is not acknowledged. */
const unacknowledged = computed(() =>
  answerOf(props.status ?? {}, notice.state.confirmed) === 'no'
    ? t('settings.maintenance.notice')
    : '',
)

/** Why a level's button cannot be used now, or '' when it can. */
function why(level: ResetLevel): string {
  return busy.value || (level === 'wipe' ? '' : unacknowledged.value)
}

const failure = computed(() => (reset.state.failure ? failureText(reset.state.failure, t, te) : ''))
/** What the level done last did; of a Wipe, whether the settings are kept. '' when none was done. */
const done = computed(() => {
  const level = reset.state.done
  if (!level) return ''
  const kept = level === 'wipe' && !reset.state.settings
  return t(`settings.maintenance.${level}.${kept ? 'doneKept' : 'done'}`)
})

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
      v-if="done"
      type="success"
      variant="tonal"
      density="compact"
      class="mb-4"
      data-testid="reset-done"
    >
      {{ done }}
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
      <v-tooltip :text="why(level)" :disabled="!why(level)" location="bottom">
        <template #activator="{ props: activator }">
          <span v-bind="activator" :data-testid="`reset-${level}-area`">
            <v-btn
              :color="COLOURS[level]"
              variant="tonal"
              min-width="9rem"
              :disabled="!!why(level)"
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

    <v-divider class="my-6" />
    <div class="text-title-small">{{ t('settings.maintenance.report.title') }}</div>
    <div class="text-body-medium mb-3" data-testid="report-text">
      {{ t('settings.maintenance.report.text') }}
    </div>
    <div class="d-flex flex-wrap mb-3" style="gap: 12px">
      <v-tooltip :text="resetting" :disabled="!resetting" location="bottom">
        <template #activator="{ props: activator }">
          <span v-bind="activator" data-testid="report-build-area">
            <v-btn
              color="primary"
              variant="tonal"
              :loading="report.state.building"
              :disabled="!!resetting"
              data-testid="report-build"
              @click="report.build()"
            >
              {{
                t(`settings.maintenance.report.${report.state.text === null ? 'build' : 'again'}`)
              }}
            </v-btn>
          </span>
        </template>
      </v-tooltip>
      <v-tooltip :text="unread" :disabled="!unread" location="bottom">
        <template #activator="{ props: activator }">
          <span v-bind="activator" data-testid="report-copy-area">
            <v-btn
              variant="tonal"
              :prepend-icon="mdiContentCopy"
              :disabled="!!unread"
              data-testid="report-copy"
              @click="report.copy()"
            >
              {{ t('settings.maintenance.report.copy') }}
            </v-btn>
          </span>
        </template>
      </v-tooltip>
      <v-tooltip :text="unread" :disabled="!unread" location="bottom">
        <template #activator="{ props: activator }">
          <span v-bind="activator" data-testid="report-save-area">
            <v-btn
              variant="tonal"
              :prepend-icon="mdiContentSaveOutline"
              :disabled="!!unread"
              data-testid="report-save"
              @click="saveReport"
            >
              {{ t('settings.maintenance.report.save') }}
            </v-btn>
          </span>
        </template>
      </v-tooltip>
      <v-tooltip :text="resetting" :disabled="!resetting" location="bottom">
        <template #activator="{ props: activator }">
          <span v-bind="activator" data-testid="report-open-logs-area">
            <v-btn
              variant="tonal"
              :prepend-icon="mdiFolderOpenOutline"
              :loading="report.state.opening"
              :disabled="!!resetting"
              data-testid="report-open-logs"
              @click="report.openLogs()"
            >
              {{ t('settings.maintenance.report.openLogs') }}
            </v-btn>
          </span>
        </template>
      </v-tooltip>
    </div>
    <v-alert
      v-for="text in [reportFailure, openFailure].filter((x) => x)"
      :key="text"
      type="error"
      variant="tonal"
      density="compact"
      class="mb-3"
      data-testid="report-failure"
    >
      {{ text }}
    </v-alert>
    <v-alert
      v-if="report.state.actionFailed"
      type="error"
      variant="tonal"
      density="compact"
      class="mb-3"
      data-testid="report-action-failure"
    >
      {{
        t(`settings.maintenance.report.${report.state.actionFailed}Failed`, {
          reason: report.state.actionReason || t('settings.unknown'),
        })
      }}
    </v-alert>
    <p v-if="report.state.done" class="text-body-medium mb-3" data-testid="report-done">
      {{ t(`settings.maintenance.report.${report.state.done}`) }}
    </p>
    <v-sheet
      v-if="report.state.text !== null"
      border
      rounded
      class="pa-3"
      style="max-height: 240px; overflow: auto"
    >
      <pre class="text-body-small" style="white-space: pre" data-testid="report-preview">{{
        report.state.text
      }}</pre>
    </v-sheet>

    <v-dialog v-model="confirming" max-width="520" data-testid="wipe-confirm">
      <v-card border>
        <v-card-title>{{ t('settings.maintenance.confirm.title') }}</v-card-title>
        <v-card-text>
          <p class="text-body-medium mb-2" data-testid="wipe-confirm-text">
            {{ t('settings.maintenance.confirm.text') }}
          </p>
          <p class="text-body-medium mb-2" data-testid="wipe-confirm-files">
            {{ t('settings.maintenance.confirm.files') }}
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
          <v-btn variant="tonal" data-testid="wipe-cancel" @click="confirming = false">
            {{ t('settings.maintenance.confirm.cancel') }}
          </v-btn>
          <v-btn color="error" variant="tonal" data-testid="wipe-confirmed" @click="wipe">
            {{ t(`settings.maintenance.confirm.${alsoSettings ? 'buttonAll' : 'buttonKeep'}`) }}
          </v-btn>
        </v-card-actions>
      </v-card>
    </v-dialog>
  </div>
</template>
