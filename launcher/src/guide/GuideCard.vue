<script setup lang="ts">
import { computed, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { mdiClose, mdiSkipNext } from '@mdi/js'
import type { Adapter } from '../adapter/types'
import { blocked, createDoctor, shownOnComputerPage } from '../composables/doctor'
import { failureText } from '../composables/failureText'
import type { Flow } from '../composables/flow'
import { PAGES, guideFor } from '../composables/guide'
import { answerOf, noticeFor } from '../composables/notice'
import { resetFor } from '../composables/reset'
import type { YaLineState } from '../composables/ya-line'
import ComputerPage from './ComputerPage.vue'
import DisplayPage from './DisplayPage.vue'
import FinishPage from './FinishPage.vue'
import FoldersPage from './FoldersPage.vue'
import InstallPage from './InstallPage.vue'
import LanguagesPage from './LanguagesPage.vue'
import LoginPage from './LoginPage.vue'
import TypingPage from './TypingPage.vue'
import WelcomePage from './WelcomePage.vue'

/**
 * The installation guide (`docs/launcher.md`), in place of the main view: nine pages in a stepper,
 * the questions first and one Installing page last. Each page shows what a ya-line command reported
 * and the settings tabs' controls; only Welcome (the terms), Shared folders and Menu and login ask.
 * Back goes to the page before, but not while an installation runs; a page whose action is done
 * already offers Skip; a guide run again from the settings can be left. While a reset runs, Install,
 * Continue, Start and Try again wait for it, as the main view's actions do; after a Wipe every page
 * is made anew, as the settings' tabs are.
 */
const props = defineProps<{ yaLine: YaLineState; flow: Flow; adapter: Adapter }>()
const { t, te } = useI18n()
const guide = guideFor(props.adapter)
const notice = noticeFor(props.adapter)
const doctor = createDoctor(props.adapter)
const reset = resetFor(props.adapter)

const page = computed(() => guide.state.page)
const index = computed(() => PAGES.indexOf(page.value) + 1)
const status = computed(() => props.yaLine.status)
const installed = computed(
  () => status.value.state === 'stopped' || status.value.state === 'running',
)
/** Whether the notice is acknowledged, as the status says, or as ya-line confirmed a moment ago. */
const answer = computed(() => answerOf(status.value, notice.state.confirmed))
/** An installation runs: this window's, or another ya-line's. */
const installing = computed(
  () => props.flow.state.busy.install || status.value.state === 'provisioning',
)

/** Why the actions wait: a reset of the Settings' Maintenance runs; '' when none does. */
const held = computed(() => (reset.state.running ? t('action.why.reset') : ''))

// The status's word on the notice stands once it changes.
watch(
  () => status.value.notice,
  () => notice.settle(),
)
// Doctor runs when its page first shows; Check again asks again.
watch(
  page,
  (now) => {
    if (now === 'computer' && !doctor.state.ran && !doctor.state.loading) void doctor.load()
  },
  { immediate: true },
)
// An installation that ends while the Installing page shows moves the guide on to Done.
watch(installed, (now, before) => {
  if (now && !before && page.value === 'install') void guide.go('finish')
})

/** Why Next cannot be pressed on Your computer, or '' when it can. */
const computerWhy = computed(() => {
  if (doctor.state.loading || !doctor.state.ran) return t('guide.why.checking')
  if (doctor.state.failure) return t('guide.why.unchecked')
  const shown = doctor.state.checks.filter(shownOnComputerPage)
  return blocked(shown) ? t('guide.computer.blocked') : ''
})

interface Forward {
  label: string
  /** Why it cannot be pressed now, or '' when it can. */
  why: string
  loading: boolean
  testid: string
  press: () => unknown
}

async function acknowledge(): Promise<void> {
  await notice.acknowledge()
  if (notice.state.confirmed) await guide.next()
}

async function install(): Promise<void> {
  // Under way at once, so that the Installing page never shows it as not started.
  void props.flow.run('install')
  await guide.go('install')
}

async function start(): Promise<void> {
  await props.flow.run('start')
  if (props.flow.state.failure?.activity !== 'start') await guide.finish()
}

/** The forward button of the page shown, or null where the page has none. */
const forward = computed<Forward | null>(() => {
  const next: Forward = {
    label: t('guide.next'),
    why: '',
    loading: false,
    testid: 'guide-next',
    press: () => guide.next(),
  }
  switch (page.value) {
    case 'welcome':
      if (answer.value === 'yes') return null
      return {
        label: t('notice.acknowledge'),
        why: answer.value === 'checking' ? t('action.why.checking') : '',
        loading: notice.state.acknowledging,
        testid: 'notice-acknowledge',
        press: acknowledge,
      }
    case 'computer':
      return { ...next, why: computerWhy.value }
    case 'login':
      if (installed.value) return next
      return {
        label: t('action.install'),
        why: installing.value ? t('action.why.provisioning') : held.value,
        loading: false,
        testid: 'guide-install',
        press: install,
      }
    case 'install':
      if (installed.value || installing.value) return null
      if (props.flow.state.failure?.activity === 'install') return null
      return {
        label: t('guide.continue'),
        why: held.value,
        loading: false,
        testid: 'guide-continue',
        press: () => props.flow.run('install'),
      }
    case 'finish':
      if (status.value.state === 'running') {
        return { ...next, label: t('guide.finish.done'), testid: 'guide-done', press: guide.finish }
      }
      return {
        label: t('guide.finish.start'),
        why: status.value.state === 'stopped' ? held.value : t('action.why.checking'),
        loading: props.flow.state.busy.start,
        testid: 'guide-start',
        press: start,
      }
    default:
      return next
  }
})

/** Whether the page's action is done already, so that Skip goes on without it. */
const skip = computed(
  () =>
    (page.value === 'welcome' && answer.value === 'yes') ||
    (page.value === 'install' && installed.value && !installing.value),
)
const back = computed(() => page.value !== 'welcome' && page.value !== 'finish')
const backWhy = computed(() => (installing.value ? t('guide.why.installing') : ''))
const kept = computed(() => (guide.state.failure ? failureText(guide.state.failure, t, te) : ''))
</script>

<template>
  <v-stepper
    :model-value="index"
    mobile
    flat
    border
    hide-actions
    data-testid="guide"
    :data-page="page"
    :data-mode="guide.state.mode"
  >
    <!-- A border, not the header's shadow, which the dark background swallows. -->
    <v-stepper-header class="elevation-0 border-b">
      <template v-for="(name, i) in PAGES" :key="name">
        <v-stepper-item
          :value="i + 1"
          :complete="i + 1 < index"
          :title="t(`guide.${name}.title`)"
        />
        <v-divider v-if="i < PAGES.length - 1" />
      </template>
    </v-stepper-header>

    <div class="d-flex align-center px-6 pt-4" style="gap: 8px">
      <h2 class="text-title-large" data-testid="guide-title">{{ t(`guide.${page}.title`) }}</h2>
      <v-spacer />
      <span class="text-body-small text-medium-emphasis" data-testid="guide-count">
        {{ t('guide.of', { n: String(index), total: String(PAGES.length) }) }}
      </span>
      <v-btn
        v-if="guide.state.mode === 'again'"
        variant="tonal"
        :prepend-icon="mdiClose"
        data-testid="guide-leave"
        @click="guide.leave()"
      >
        {{ t('guide.leave') }}
      </v-btn>
    </div>
    <v-alert
      v-if="kept"
      type="warning"
      variant="tonal"
      density="compact"
      class="mx-6 mt-2"
      data-testid="guide-not-kept"
    >
      {{ t('guide.notKept', { reason: kept }) }}
    </v-alert>

    <v-stepper-window :key="reset.state.wipes" :model-value="index" class="ma-0">
      <v-stepper-window-item
        v-for="(name, i) in PAGES"
        :key="name"
        :value="i + 1"
        :transition="false"
        :reverse-transition="false"
      >
        <div class="px-6 pt-2 pb-4">
          <WelcomePage
            v-if="name === 'welcome'"
            :adapter="adapter"
            :notice="notice"
            :acknowledged="answer === 'yes'"
          />
          <ComputerPage
            v-else-if="name === 'computer'"
            :adapter="adapter"
            :doctor="doctor.state"
            :recheck="doctor.load"
          />
          <LanguagesPage
            v-else-if="name === 'languages'"
            :adapter="adapter"
            :installed="installed"
            :status="status"
          />
          <TypingPage v-else-if="name === 'typing'" :adapter="adapter" />
          <DisplayPage v-else-if="name === 'display'" :adapter="adapter" />
          <FoldersPage v-else-if="name === 'folders'" :adapter="adapter" />
          <LoginPage v-else-if="name === 'login'" :adapter="adapter" :status="status" />
          <InstallPage
            v-else-if="name === 'install'"
            :flow="flow.state"
            :status="status"
            :installed="installed"
            :held="held"
            @retry="flow.run('install')"
          />
          <FinishPage v-else :flow="flow.state" :held="held" @retry="start" />
        </div>
      </v-stepper-window-item>
    </v-stepper-window>

    <div class="d-flex align-center flex-wrap px-6 pb-6" style="gap: 8px">
      <v-tooltip v-if="back" :text="backWhy" :disabled="!backWhy" location="top">
        <template #activator="{ props: activator }">
          <span v-bind="activator" data-testid="guide-back-area">
            <v-btn
              variant="tonal"
              :disabled="!!backWhy"
              data-testid="guide-back"
              @click="guide.back()"
            >
              {{ t('guide.back') }}
            </v-btn>
          </span>
        </template>
      </v-tooltip>
      <v-spacer />
      <v-btn
        v-if="skip"
        variant="tonal"
        :append-icon="mdiSkipNext"
        data-testid="guide-skip"
        @click="guide.next()"
      >
        {{ t('guide.skip') }}
      </v-btn>
      <v-tooltip v-if="forward" :text="forward.why" :disabled="!forward.why" location="top">
        <template #activator="{ props: activator }">
          <span v-bind="activator" data-testid="guide-forward-area">
            <v-btn
              color="primary"
              variant="tonal"
              min-width="140"
              :loading="forward.loading"
              :disabled="!!forward.why || forward.loading"
              :data-testid="forward.testid"
              @click="forward.press()"
            >
              {{ forward.label }}
            </v-btn>
          </span>
        </template>
      </v-tooltip>
    </div>
  </v-stepper>
</template>
