<script setup lang="ts">
import { computed, onMounted } from 'vue'
import { useI18n } from 'vue-i18n'
import type { Adapter } from '../../adapter/types'
import { failureText } from '../../composables/failureText'
import { PLACES, createPlaces } from '../../composables/places'
import { createSetting } from '../../composables/setting'
import { formatBytes } from '../../format/bytes'
import { LOCALES, resolveLocale, setLocale, systemLanguages } from '../../i18n'
import CompatibilitySetting from '../CompatibilitySetting.vue'

/**
 * General: the window's language, whether the application starts, hidden, when the user logs in
 * (which says how to show it where the status finds no tray), the Compatibility list and its daily
 * fetch (`CompatibilitySetting.vue`), whether the Tray bridge presents the application's tray icon,
 * whether yal asks a tiling compositor to bring the application's window into view and keep its
 * popups from the keyboard, whether it hides the shadow frames the application draws around its
 * windows, and where yal keeps its files with the space each takes.
 */
// `status` is the dialog's for every tab; General reads where the application's tray icon shows.
const props = defineProps<{ adapter: Adapter; status?: Record<string, string> }>()
const { t, te, locale } = useI18n()

const language = createSetting(props.adapter, 'general.language')
const startOnLogin = createSetting(props.adapter, 'general.start_on_login')
const trayBridge = createSetting(props.adapter, 'tray.bridge')
const compositorRules = createSetting(props.adapter, 'compositor.rules')
const shadows = createSetting(props.adapter, 'shadows.hide')
const places = createPlaces(props.adapter)

const LANGUAGES = ['system', ...LOCALES] as const
const languages = computed(() =>
  LANGUAGES.map((value) => ({ value, title: t(`settings.general.languages.${value}`) })),
)

/** Why the select cannot be used now, or '' when it can. */
const languageBusy = computed(() => {
  if (language.state.loading) return t('settings.loading')
  return language.state.saving ? t('settings.saving') : ''
})
const languageMessages = computed(() => {
  if (language.state.loading) return [t('settings.loading')]
  return language.state.restart ? [t('settings.restart')] : []
})
const languageErrors = computed(() =>
  language.state.failure ? [failureText(language.state.failure, t, te)] : [],
)

/** Why the start-on-login switch cannot be used now, or '' when it can. */
const startBusy = computed(() => {
  if (startOnLogin.state.loading) return t('settings.loading')
  if (startOnLogin.state.saving) return t('settings.saving')
  return startOnLogin.state.value === undefined ? t('settings.unknown') : ''
})
/** What starting on login does, and, where the status finds no tray, how to show the application. */
const startMessages = computed(() => {
  if (startOnLogin.state.loading) return [t('settings.loading')]
  return [
    t('settings.general.startOnLoginHint'),
    ...(props.status?.tray === 'none' ? [t('settings.general.startOnLoginNoTray')] : []),
  ]
})
const startErrors = computed(() =>
  startOnLogin.state.failure ? [failureText(startOnLogin.state.failure, t, te)] : [],
)

/** Why the switch cannot be used now, or '' when it can. */
const trayBusy = computed(() => {
  if (trayBridge.state.loading) return t('settings.loading')
  if (trayBridge.state.saving) return t('settings.saving')
  return trayBridge.state.value === undefined ? t('settings.unknown') : ''
})
const trayMessages = computed(() => {
  if (trayBridge.state.loading) return [t('settings.loading')]
  return [
    t('settings.general.trayBridgeHint'),
    ...(trayBridge.state.restart ? [t('settings.restart')] : []),
  ]
})
const trayErrors = computed(() =>
  trayBridge.state.failure ? [failureText(trayBridge.state.failure, t, te)] : [],
)
/** Why the compositor switch cannot be used now, or '' when it can. */
const compositorBusy = computed(() => {
  if (compositorRules.state.loading) return t('settings.loading')
  if (compositorRules.state.saving) return t('settings.saving')
  return compositorRules.state.value === undefined ? t('settings.unknown') : ''
})
const compositorMessages = computed(() => {
  if (compositorRules.state.loading) return [t('settings.loading')]
  return [
    t('settings.general.compositorRulesHint'),
    ...(compositorRules.state.restart ? [t('settings.restart')] : []),
  ]
})
const compositorErrors = computed(() =>
  compositorRules.state.failure ? [failureText(compositorRules.state.failure, t, te)] : [],
)
/** Why the shadow switch cannot be used now, or '' when it can. */
const shadowsBusy = computed(() => {
  if (shadows.state.loading) return t('settings.loading')
  if (shadows.state.saving) return t('settings.saving')
  return shadows.state.value === undefined ? t('settings.unknown') : ''
})
const shadowsMessages = computed(() => {
  if (shadows.state.loading) return [t('settings.loading')]
  return [
    t('settings.general.shadowsHint'),
    ...(shadows.state.restart ? [t('settings.restart')] : []),
  ]
})
const shadowsErrors = computed(() =>
  shadows.state.failure ? [failureText(shadows.state.failure, t, te)] : [],
)
const placesFailure = computed(() =>
  places.state.failure ? failureText(places.state.failure, t, te) : '',
)

/** A path in pieces that end at each slash, so that a long one wraps between its folders. */
function segments(path: string | undefined): string[] {
  return (path ?? '').split(/(?<=\/)/)
}

async function choose(value: string): Promise<void> {
  if (await language.change(value)) {
    setLocale(resolveLocale(language.state.value, systemLanguages()))
  }
}

async function switchStart(on: boolean | null): Promise<void> {
  await startOnLogin.change(on ? 'true' : 'false')
}

async function switchTray(on: boolean | null): Promise<void> {
  await trayBridge.change(on ? 'true' : 'false')
}

async function switchCompositor(on: boolean | null): Promise<void> {
  await compositorRules.change(on ? 'true' : 'false')
}

async function switchShadows(on: boolean | null): Promise<void> {
  await shadows.change(on ? 'true' : 'false')
}

onMounted(() => {
  void language.load()
  void startOnLogin.load()
  void trayBridge.load()
  void compositorRules.load()
  void shadows.load()
  void places.load()
})
</script>

<template>
  <div class="pa-6">
    <v-tooltip :text="languageBusy" :disabled="!languageBusy" location="bottom">
      <template #activator="{ props: activator }">
        <div v-bind="activator" data-testid="setting-language-area">
          <v-select
            :label="t('settings.general.language')"
            :items="languages"
            :model-value="language.state.value"
            :loading="!!languageBusy"
            :disabled="!!languageBusy"
            :messages="languageMessages"
            :error-messages="languageErrors"
            variant="outlined"
            data-testid="setting-language"
            @update:model-value="choose"
          >
            <!-- Vuetify sets a hint's lines 12 pixels apart, which CJK glyphs overflow when a hint
                 wraps: the hint takes the small body text's line height. -->
            <template #message="{ message }">
              <span class="text-body-small">{{ message }}</span>
            </template>
          </v-select>
        </div>
      </template>
    </v-tooltip>

    <v-tooltip :text="startBusy" :disabled="!startBusy" location="bottom">
      <template #activator="{ props: activator }">
        <div v-bind="activator" class="mt-2" data-testid="setting-start-on-login-area">
          <v-switch
            :label="t('settings.general.startOnLogin')"
            :model-value="startOnLogin.state.value === 'true'"
            :indeterminate="startOnLogin.state.value === undefined"
            :loading="startOnLogin.state.loading || startOnLogin.state.saving"
            :disabled="!!startBusy"
            :messages="startMessages"
            :error-messages="startErrors"
            color="primary"
            data-testid="setting-start-on-login"
            @update:model-value="switchStart"
          >
            <template #message="{ message }">
              <span class="text-body-small">{{ message }}</span>
            </template>
          </v-switch>
        </div>
      </template>
    </v-tooltip>

    <CompatibilitySetting class="mt-2" :adapter="adapter" />

    <v-tooltip :text="trayBusy" :disabled="!trayBusy" location="bottom">
      <template #activator="{ props: activator }">
        <div v-bind="activator" class="mt-2" data-testid="setting-tray-bridge-area">
          <v-switch
            :label="t('settings.general.trayBridge')"
            :model-value="trayBridge.state.value === 'true'"
            :indeterminate="trayBridge.state.value === undefined"
            :loading="trayBridge.state.loading || trayBridge.state.saving"
            :disabled="!!trayBusy"
            :messages="trayMessages"
            :error-messages="trayErrors"
            color="primary"
            data-testid="setting-tray-bridge"
            @update:model-value="switchTray"
          >
            <template #message="{ message }">
              <span class="text-body-small">{{ message }}</span>
            </template>
          </v-switch>
        </div>
      </template>
    </v-tooltip>

    <v-tooltip :text="compositorBusy" :disabled="!compositorBusy" location="bottom">
      <template #activator="{ props: activator }">
        <div v-bind="activator" class="mt-2" data-testid="setting-compositor-rules-area">
          <v-switch
            :label="t('settings.general.compositorRules')"
            :model-value="compositorRules.state.value === 'true'"
            :indeterminate="compositorRules.state.value === undefined"
            :loading="compositorRules.state.loading || compositorRules.state.saving"
            :disabled="!!compositorBusy"
            :messages="compositorMessages"
            :error-messages="compositorErrors"
            color="primary"
            data-testid="setting-compositor-rules"
            @update:model-value="switchCompositor"
          >
            <template #message="{ message }">
              <span class="text-body-small">{{ message }}</span>
            </template>
          </v-switch>
        </div>
      </template>
    </v-tooltip>

    <v-tooltip :text="shadowsBusy" :disabled="!shadowsBusy" location="bottom">
      <template #activator="{ props: activator }">
        <div v-bind="activator" class="mt-2" data-testid="setting-shadows-area">
          <v-switch
            :label="t('settings.general.shadows')"
            :model-value="shadows.state.value === 'true'"
            :indeterminate="shadows.state.value === undefined"
            :loading="shadows.state.loading || shadows.state.saving"
            :disabled="!!shadowsBusy"
            :messages="shadowsMessages"
            :error-messages="shadowsErrors"
            color="primary"
            data-testid="setting-shadows"
            @update:model-value="switchShadows"
          >
            <template #message="{ message }">
              <span class="text-body-small">{{ message }}</span>
            </template>
          </v-switch>
        </div>
      </template>
    </v-tooltip>

    <div class="text-title-medium mt-4 mb-1">{{ t('settings.general.places.title') }}</div>
    <v-alert
      v-if="placesFailure"
      type="error"
      variant="tonal"
      density="compact"
      class="mb-2"
      data-testid="places-error"
    >
      {{ placesFailure }}
    </v-alert>
    <v-table density="compact" data-testid="places">
      <tbody>
        <tr
          v-for="name in PLACES"
          :key="name"
          :data-testid="`place-${name}`"
          :data-state="places.state.places[name].state"
        >
          <th class="text-no-wrap">{{ t(`settings.general.places.${name}`) }}</th>
          <td class="text-break" data-testid="place-path">
            <code v-if="places.state.places[name].path"
              ><template v-for="(part, i) in segments(places.state.places[name].path)" :key="i"
                >{{ part }}<wbr /></template
            ></code>
            <span v-else-if="!places.state.done" class="text-medium-emphasis">{{
              t('settings.loading')
            }}</span>
            <span v-else class="text-medium-emphasis">{{ t('settings.unknown') }}</span>
          </td>
          <td class="text-no-wrap text-right" data-testid="place-size">
            <template v-if="places.state.places[name].state === 'measuring'">
              <v-progress-circular indeterminate size="14" width="2" class="mr-1" />
              {{ t('settings.general.size.measuring') }}
            </template>
            <template v-else-if="places.state.places[name].state === 'measured'">
              {{ formatBytes(places.state.places[name].size ?? 0, locale) }}
            </template>
            <template v-else-if="places.state.places[name].state === 'absent'">
              {{ t('settings.general.size.absent') }}
            </template>
            <template v-else>{{ t('settings.unknown') }}</template>
          </td>
        </tr>
      </tbody>
    </v-table>
  </div>
</template>
