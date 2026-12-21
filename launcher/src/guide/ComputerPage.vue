<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  mdiAlertCircle,
  mdiAlertOutline,
  mdiCheckCircle,
  mdiChevronDown,
  mdiChevronUp,
  mdiContentCopy,
  mdiHelpCircleOutline,
  mdiInformationOutline,
  mdiRefresh,
} from '@mdi/js'
import type { Adapter } from '../adapter/types'
import {
  blocked,
  shownOnComputerPage,
  type DoctorCheck,
  type DoctorState,
} from '../composables/doctor'
import { failureText } from '../composables/failureText'

/**
 * Your computer: Doctor's checks of the Host, but those another page shows. When no blocker
 * failed, one line says the computer is ready, and Details lists every check; each check that
 * failed shows what is wrong and its remedy, in the window's language, with the command that
 * installs what is missing and Copy. Check again asks ya-line again. In Details a check's icon says
 * its result to a screen reader, from which Vuetify hides an icon unless `aria-hidden` is given.
 */
const props = defineProps<{
  adapter: Adapter
  doctor: DoctorState
  /** Asks ya-line again. */
  recheck: () => Promise<void>
}>()
const { t, te } = useI18n()
const details = ref(false)
const copied = ref<string | null>(null)
const copyFailed = ref(false)

const shown = computed(() => props.doctor.checks.filter(shownOnComputerPage))
const SEVERITY = ['blocker', 'warning', 'info']
/** The checks that failed, the blockers first. */
const failed = computed(() =>
  shown.value
    .filter((check) => check.result === 'failed')
    .sort((a, b) => SEVERITY.indexOf(a.severity) - SEVERITY.indexOf(b.severity)),
)
const ready = computed(() => props.doctor.ran && !props.doctor.failure && !blocked(shown.value))
/** The checks Details lists: those that looked at something here. */
const listed = computed(() => shown.value.filter((check) => check.result !== 'skipped'))

function name(check: DoctorCheck): string {
  const key = `doctor.${check.code}.name`
  return te(key) ? t(key) : check.code
}

function words(check: DoctorCheck, part: 'message' | 'remedy'): string {
  const key = `error.codes.${check.code}.${part}`
  return te(key) ? t(key) : ''
}

function resultLabel(check: DoctorCheck): string {
  const key = `guide.computer.result.${check.result}`
  return te(key) ? t(key) : check.result
}

function icon(check: DoctorCheck): { icon: string; color: string } {
  if (check.result === 'passed') return { icon: mdiCheckCircle, color: 'success' }
  if (check.result !== 'failed') return { icon: mdiHelpCircleOutline, color: 'grey' }
  if (check.severity === 'blocker') return { icon: mdiAlertCircle, color: 'error' }
  if (check.severity === 'warning') return { icon: mdiAlertOutline, color: 'warning' }
  return { icon: mdiInformationOutline, color: 'info' }
}

async function copy(command: string): Promise<void> {
  copyFailed.value = false
  try {
    await props.adapter.copyText(command)
    copied.value = command
  } catch {
    copied.value = null
    copyFailed.value = true
  }
}
</script>

<template>
  <div data-testid="guide-computer">
    <div v-if="doctor.loading" class="d-flex align-center ga-3" data-testid="computer-checking">
      <v-progress-circular indeterminate size="20" width="2" />
      <span>{{ t('guide.computer.checking') }}</span>
    </div>
    <template v-else-if="doctor.ran">
      <v-alert
        v-if="doctor.failure"
        type="error"
        variant="tonal"
        density="compact"
        data-testid="computer-failure"
      >
        {{ failureText(doctor.failure, t, te) }}
      </v-alert>
      <div
        v-else-if="ready"
        class="d-flex align-center flex-wrap ga-2"
        data-testid="computer-ready"
      >
        <v-icon :icon="mdiCheckCircle" color="success" />
        <span class="text-body-medium">{{ t('guide.computer.ready') }}</span>
      </div>

      <div
        v-for="check in failed"
        :key="check.code"
        class="d-flex mt-4"
        style="gap: 12px"
        data-testid="computer-problem"
        :data-code="check.code"
        :data-severity="check.severity"
      >
        <v-icon :icon="icon(check).icon" :color="icon(check).color" />
        <div class="flex-grow-1">
          <div class="text-title-small">{{ name(check) }}</div>
          <div class="text-body-medium" data-testid="problem-message">
            {{ words(check, 'message') }}
          </div>
          <div class="text-body-medium" data-testid="problem-remedy">
            {{ words(check, 'remedy') }}
          </div>
          <div v-if="check.install" class="d-flex align-center flex-wrap mt-1" style="gap: 8px">
            <code class="text-body-small" data-testid="problem-install">{{ check.install }}</code>
            <v-btn
              variant="tonal"
              size="small"
              :prepend-icon="mdiContentCopy"
              data-testid="problem-copy"
              @click="copy(check.install)"
            >
              {{ copied === check.install ? t('guide.computer.copied') : t('guide.computer.copy') }}
            </v-btn>
          </div>
        </div>
      </div>
      <p
        v-if="copyFailed"
        class="text-body-small text-error mt-2"
        data-testid="problem-copy-failed"
      >
        {{ t('guide.computer.copyFailed') }}
      </p>

      <div class="d-flex flex-wrap mt-4" style="gap: 8px">
        <v-btn
          v-if="listed.length > 0"
          variant="tonal"
          :prepend-icon="details ? mdiChevronUp : mdiChevronDown"
          data-testid="computer-details"
          @click="details = !details"
        >
          {{ details ? t('guide.computer.hideDetails') : t('guide.computer.details') }}
        </v-btn>
        <v-btn
          variant="tonal"
          :prepend-icon="mdiRefresh"
          data-testid="computer-check-again"
          @click="recheck()"
        >
          {{ t('guide.computer.checkAgain') }}
        </v-btn>
      </div>
      <v-list v-if="details" density="compact" class="py-0" data-testid="computer-checks">
        <v-list-item
          v-for="check in listed"
          :key="check.code"
          data-testid="computer-check"
          :data-code="check.code"
          :data-result="check.result"
        >
          <template #prepend>
            <v-icon
              :icon="icon(check).icon"
              :color="icon(check).color"
              size="small"
              role="img"
              aria-hidden="false"
              :aria-label="resultLabel(check)"
            />
          </template>
          <v-list-item-title class="text-body-medium">{{ name(check) }}</v-list-item-title>
        </v-list-item>
      </v-list>
    </template>
  </div>
</template>
