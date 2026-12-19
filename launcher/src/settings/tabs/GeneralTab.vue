<script setup lang="ts">
import { computed, onMounted } from 'vue'
import { useI18n } from 'vue-i18n'
import { mdiSignDirection } from '@mdi/js'
import type { Adapter } from '../../adapter/types'
import { failureText } from '../../composables/failureText'
import { guideFor } from '../../composables/guide'
import { PLACES, createPlaces } from '../../composables/places'
import { createSetting } from '../../composables/setting'
import { formatBytes } from '../../format/bytes'
import CompatibilitySetting from '../CompatibilitySetting.vue'
import ResizeSetting from '../ResizeSetting.vue'
import UpdateSetting from '../UpdateSetting.vue'
import LanguageSetting from '../sections/LanguageSetting.vue'
import LocaleSetting from '../sections/LocaleSetting.vue'
import StartOnLogin from '../sections/StartOnLogin.vue'

/**
 * General: the installation guide, run again from its first page; the window's language; the
 * application's language and region (`LocaleSetting.vue`); whether the application starts, hidden,
 * when the user logs in, which says how to show it where the status finds no tray (this and the
 * window's language are the guide's sections too); the Compatibility list and its daily fetch
 * (`CompatibilitySetting.vue`); updates of ya-line itself, the looks for them and which AppImage an
 * update downloads (`UpdateSetting.vue`); whether the Tray bridge presents the application's tray icon;
 * whether ya-line asks a tiling compositor to bring the application's window into view and keep its
 * popups from the keyboard; whether it hides the shadow frames the application draws around its
 * windows, and which sides of them resize a window while they are hidden (`ResizeSetting.vue`); and
 * where ya-line keeps its files with the space each takes.
 */
// `status` is the settings' for every tab; General reads where the application's tray icon shows.
const props = defineProps<{ adapter: Adapter; status?: Record<string, string> }>()
const { t, te, locale } = useI18n()

const guide = guideFor(props.adapter)
const trayBridge = createSetting(props.adapter, 'tray.bridge')
const compositorRules = createSetting(props.adapter, 'compositor.rules')
const shadows = createSetting(props.adapter, 'shadows.hide')
const places = createPlaces(props.adapter)

/** Why the guide cannot be run again now, or '' when it can. */
const guideBusy = computed(() => {
  if (guide.state.shown) return t('settings.general.guideShown')
  return props.status?.state === 'provisioning' ? t('action.why.provisioning') : ''
})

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
  void trayBridge.load()
  void compositorRules.load()
  void shadows.load()
  void places.load()
})
</script>

<template>
  <div class="pa-6">
    <v-tooltip :text="guideBusy" :disabled="!guideBusy" location="bottom">
      <template #activator="{ props: activator }">
        <div v-bind="activator" class="mb-4" data-testid="guide-again-area">
          <v-btn
            variant="tonal"
            :prepend-icon="mdiSignDirection"
            :disabled="!!guideBusy"
            data-testid="guide-again"
            @click="guide.again()"
          >
            {{ t('settings.general.guideAgain') }}
          </v-btn>
        </div>
      </template>
    </v-tooltip>

    <LanguageSetting :adapter="adapter" />

    <div class="mt-2">
      <LocaleSetting :adapter="adapter" />
    </div>

    <div class="mt-2">
      <StartOnLogin :adapter="adapter" :status="status" />
    </div>

    <CompatibilitySetting class="mt-2" :adapter="adapter" />

    <UpdateSetting class="mt-4" :adapter="adapter" />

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

    <ResizeSetting class="mt-2" :adapter="adapter" />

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
