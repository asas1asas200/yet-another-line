<script setup lang="ts">
import {
  computed,
  onBeforeUnmount,
  onMounted,
  reactive,
  ref,
  shallowRef,
  watch,
  watchEffect,
} from 'vue'
import { useI18n } from 'vue-i18n'
import { mdiArrowLeft, mdiCogOutline } from '@mdi/js'
import { createAdapter, type Adapter } from './adapter'
import StatusCard from './components/StatusCard.vue'
import GuideCard from './guide/GuideCard.vue'
import SettingsView from './settings/SettingsView.vue'
import { createFlow, type Activity } from './composables/flow'
import { guideFor, type Guide } from './composables/guide'
import { resetFor } from './composables/reset'
import { changesSoFar, noteApplicationRestarted, noteApplicationState } from './composables/setting'
import { createYaLineState, followStatus, readSetting, runCommand } from './composables/ya-line'
import { resolveLocale, setLocale, systemLanguages } from './i18n'

const { t } = useI18n()
const yaLine = createYaLineState()
const flow = createFlow(yaLine)
/** The language is settled before any state is shown, so nothing flashes in another language. */
const ui = reactive({ languageSettled: false })
/** The adapter, once made; the settings need it. */
const adapter = shallowRef<Adapter | null>(null)
/** The installation guide (`docs/launcher.md`), once there is an adapter. */
const guide = shallowRef<Guide | null>(null)
/**
 * Whether the settings show in place of the main view. The main view stays as it is behind them,
 * so that what it was doing goes on; the settings are made anew each time they open.
 */
const settingsOpen = ref(false)

/**
 * Runs an action of the main view or of the restart notice. Of the changes that wait for a restart
 * of the application, one that went through leaves only those made since it began.
 */
async function run(activity: Activity): Promise<void> {
  const before = changesSoFar()
  await flow.run(activity)
  if (activity === 'restartApplication' && flow.state.failure?.activity !== activity) {
    noteApplicationRestarted(before)
  }
}

/**
 * Whether the window knows whether the guide shows in place of the main view; until it does, the
 * main view offers no action, so that its Install does not show before the guide.
 */
const guideSettled = computed(
  () =>
    !guide.value ||
    guide.value.state.decided ||
    yaLine.unavailable ||
    yaLine.lost ||
    yaLine.error !== null ||
    yaLine.status.state === 'unknown',
)
/** The settings button's tooltip: what it does, or why it cannot be used yet. */
const settingsWhy = computed(() => {
  if (yaLine.unavailable) return t('action.why.noYaLine')
  return adapter.value ? t('settings.open') : t('action.why.checking')
})
let unsubscribe: (() => void) | undefined

watchEffect(() => {
  document.title = t('app.name')
})

// The settings say a change needs a restart only while the application runs or is being started.
watch(
  () => [yaLine.status.state, flow.state.busy.start || flow.state.busy.restartApplication] as const,
  ([state, starting]) => noteApplicationState(state, starting),
  { immediate: true },
)
// Maintenance says that a Wipe removed everything only until ya-line installs again.
watch(
  () => yaLine.status.state,
  (state) => {
    if (adapter.value) resetFor(adapter.value).noteState(state)
  },
)

// The guide decides where it shows once it has read its place and a status has said the state.
watch(
  () => [yaLine.status.state, guide.value] as const,
  () => guide.value?.decide(yaLine.status),
)
// An installation removed while the window is open, as by a Wipe, has the guide decide again: the
// main view offers Install, and a guide on Done goes back to Installing. A Wipe removes the settings
// last, seconds later, when they go too, and the acknowledgement of the notice with them: once the
// status says that is gone, the guide decides once more, and is back on its first page. A guide run
// again stays, and one on another page has nothing to decide until the settings go.
watch(
  () => [yaLine.status.state, yaLine.status.notice] as const,
  async ([state, notice], [stateBefore, noticeBefore]) => {
    const known = guide.value
    if (!known || state !== 'not-installed') return
    const removed = !['not-installed', 'unknown', undefined].includes(stateBefore)
    const settingsGone = noticeBefore === 'yes' && notice === 'no'
    if (!removed && !settingsGone) return
    const { shown, mode, page } = known.state
    if (shown && (mode === 'again' || (page !== 'finish' && !settingsGone))) return
    await known.load()
    known.decide(yaLine.status)
  },
)
// As the window opens while no Supervisor runs, so while the application does not run, ya-line looks
// for a newer release of itself, once, unless its looks are switched off (`docs/update.md`): the
// status, which reads what the look found, says so when it is out.
let looked = false
watch(
  () => [yaLine.status.supervisor, adapter.value] as const,
  ([supervisor, made]) => {
    if (looked || !made || supervisor === undefined) return
    looked = true
    if (supervisor !== 'running') {
      void runCommand(made, ['update', 'check', '--opening']).catch(() => {})
    }
  },
)
// The guide run again from the settings takes the window: the settings close. A first install's
// guide shows once it has read its place, which takes a moment on a busy computer: settings opened
// before that stay open, the guide behind them.
watch(
  () => guide.value?.state.shown,
  (shown) => {
    if (shown && guide.value?.state.mode === 'again') settingsOpen.value = false
  },
)

onMounted(async () => {
  let made: Adapter
  try {
    made = await createAdapter()
  } catch {
    yaLine.unavailable = true
    yaLine.loading = false
    ui.languageSettled = true
    return
  }
  adapter.value = made
  const madeGuide = guideFor(made)
  guide.value = madeGuide
  void madeGuide.load().then(() => madeGuide.decide(yaLine.status))
  const language = readSetting(made, 'general.language')
    .then(({ value, error }) => {
      setLocale(resolveLocale(value, systemLanguages()))
      if (error) yaLine.failure = error
    })
    .catch(() => setLocale(resolveLocale(undefined, systemLanguages())))
    .finally(() => {
      ui.languageSettled = true
    })
  flow.attach(made)
  unsubscribe = await followStatus(made, yaLine)
  await language
})

onBeforeUnmount(() => unsubscribe?.())
window.addEventListener('pagehide', () => unsubscribe?.())
</script>

<template>
  <v-app>
    <v-app-bar flat border="b" density="comfortable">
      <template v-if="settingsOpen" #prepend>
        <v-btn
          icon
          :aria-label="t('settings.close')"
          data-testid="settings-close"
          @click="settingsOpen = false"
        >
          <v-icon :icon="mdiArrowLeft" />
        </v-btn>
      </template>
      <v-app-bar-title>
        <span v-if="settingsOpen" data-testid="settings-title">{{ t('settings.title') }}</span>
        <span v-else class="text-accent font-weight-bold" data-testid="product">
          {{ t('app.name') }}
        </span>
      </v-app-bar-title>
      <template v-if="!settingsOpen" #append>
        <v-tooltip :text="settingsWhy" location="bottom">
          <template #activator="{ props: activator }">
            <span v-bind="activator" data-testid="open-settings-area">
              <v-btn
                icon
                :disabled="!adapter || yaLine.unavailable"
                :aria-label="t('settings.open')"
                data-testid="open-settings"
                @click="settingsOpen = true"
              >
                <v-icon :icon="mdiCogOutline" />
              </v-btn>
            </span>
          </template>
        </v-tooltip>
      </template>
    </v-app-bar>
    <v-main>
      <SettingsView
        v-if="adapter && settingsOpen"
        :adapter="adapter"
        :status="yaLine.status"
        :flow="flow.state"
        @run="run"
        @close="settingsOpen = false"
      />
      <v-container
        v-show="!settingsOpen"
        class="pa-6"
        style="max-width: 560px"
        data-testid="main-view"
      >
        <GuideCard
          v-if="adapter && guide?.state.shown"
          :ya-line="yaLine"
          :flow="flow"
          :adapter="adapter"
        />
        <StatusCard
          v-else
          :ya-line="yaLine"
          :flow="flow.state"
          :settled="ui.languageSettled"
          :waiting="!guideSettled"
          :adapter="adapter"
          @run="run"
        />
      </v-container>
    </v-main>
  </v-app>
</template>
