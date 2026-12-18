<script setup lang="ts">
import { computed, onMounted } from 'vue'
import { useI18n } from 'vue-i18n'
import type { Adapter } from '../../adapter/types'
import { failureText } from '../../composables/failureText'
import { createInput } from '../../composables/input'
import { createSetting } from '../../composables/setting'

/**
 * The input method the desktop runs, as ya-line found it, and the input method and the input style
 * Wine is set up for, each of which can be named instead of left to ya-line. The Input tab shows
 * the choices; the guide's Typing page shows the values in two lines (`summary`) until Change asks
 * for the choices. /
 */
const props = defineProps<{ adapter: Adapter; summary?: boolean }>()
const { t, te } = useI18n()

const method = createSetting(props.adapter, 'input.method')
const style = createSetting(props.adapter, 'input.style')
const input = createInput(props.adapter)

const METHODS = ['fcitx5', 'ibus', 'none'] as const
const STYLES = ['over-the-spot', 'root'] as const

function named(kind: 'methods' | 'styles', value: string | undefined): string {
  const key = `settings.input.${kind}.${value ?? ''}`
  return value !== undefined && te(key) ? t(key) : t('settings.unknown')
}

/** What Automatic stands for: what ya-line found, once it has said. */
const automatic = computed(() => {
  if (input.state.found === undefined) return t('settings.input.automatic')
  const value =
    input.state.found === 'other'
      ? (input.state.foundServer ?? t('settings.unknown'))
      : named('methods', input.state.found)
  return t('settings.input.auto', { value })
})
const methods = computed(() => [
  { value: 'auto', title: automatic.value },
  ...METHODS.map((value) => ({ value, title: named('methods', value) })),
])
const styles = computed(() => [
  {
    value: 'auto',
    title:
      input.state.styleDefault === undefined
        ? t('settings.input.automatic')
        : t('settings.input.auto', { value: named('styles', input.state.styleDefault) }),
  },
  ...STYLES.map((value) => ({ value, title: named('styles', value) })),
])

/** What the desktop runs, in a sentence; empty until ya-line has said. */
const found = computed(() => {
  if (input.state.loading) return t('settings.loading')
  if (input.state.failure) return failureText(input.state.failure, t, te)
  switch (input.state.found) {
    case undefined:
      return ''
    case 'none':
      return t('settings.input.foundNone')
    case 'unknown':
      return t('settings.input.foundUnknown')
    case 'other':
      return t('settings.input.foundOther', { name: input.state.foundServer ?? '' })
    default:
      return t('settings.input.found', { method: named('methods', input.state.found) })
  }
})

/** Why a select cannot be used now, or '' when it can: a setting that could not be read can
 * still be set. */
function busyOf(setting: typeof method): string {
  if (setting.state.loading) return t('settings.loading')
  return setting.state.saving ? t('settings.saving') : ''
}
const methodBusy = computed(() => busyOf(method))
const styleBusy = computed(() => busyOf(style))

function messagesOf(setting: typeof method, hint: string): string[] {
  if (setting.state.loading) return [t('settings.loading')]
  return [t(hint), ...(setting.state.restart ? [t('settings.restart')] : [])]
}
const methodMessages = computed(() => messagesOf(method, 'settings.input.methodHint'))
const styleMessages = computed(() => messagesOf(style, 'settings.input.styleHint'))
const methodErrors = computed(() =>
  method.state.failure ? [failureText(method.state.failure, t, te)] : [],
)
const styleErrors = computed(() =>
  style.state.failure ? [failureText(style.state.failure, t, te)] : [],
)

/** A setting's value in words: its choice's title, loading while it is read. */
function valueOf(setting: typeof method, items: { value: string; title: string }[]): string {
  if (setting.state.loading) return t('settings.loading')
  return items.find((item) => item.value === setting.state.value)?.title ?? t('settings.unknown')
}

// A change of either asks ya-line again, so that what is shown is what ya-line reports now.
async function chooseMethod(value: string): Promise<void> {
  if (await method.change(value)) void input.load()
}

async function chooseStyle(value: string): Promise<void> {
  if (await style.change(value)) void input.load()
}

onMounted(() => {
  void method.load()
  void style.load()
  void input.load()
})
</script>

<template>
  <div>
    <p class="text-body-medium mb-4" data-testid="input-found">{{ found }}</p>
    <v-alert
      v-if="input.state.xim === 'no'"
      type="warning"
      variant="tonal"
      density="compact"
      class="mb-4"
      data-testid="input-no-xim"
    >
      {{ t('settings.input.noXim') }}
    </v-alert>

    <div v-if="summary" data-testid="input-summary">
      <p class="text-body-medium" data-testid="input-method-summary">
        {{
          t('guide.valueOf', { name: t('settings.input.method'), value: valueOf(method, methods) })
        }}
      </p>
      <p class="text-body-medium" data-testid="input-style-summary">
        {{ t('guide.valueOf', { name: t('settings.input.style'), value: valueOf(style, styles) }) }}
      </p>
    </div>
    <template v-else>
      <v-tooltip :text="methodBusy" :disabled="!methodBusy" location="bottom">
        <template #activator="{ props: activator }">
          <div v-bind="activator" data-testid="setting-input-method-area">
            <v-select
              :label="t('settings.input.method')"
              :items="methods"
              :model-value="method.state.value"
              :loading="!!methodBusy"
              :disabled="!!methodBusy"
              :messages="methodMessages"
              :error-messages="methodErrors"
              variant="outlined"
              data-testid="setting-input-method"
              @update:model-value="chooseMethod"
            >
              <template #message="{ message }">
                <span class="text-body-small">{{ message }}</span>
              </template>
            </v-select>
          </div>
        </template>
      </v-tooltip>

      <v-tooltip :text="styleBusy" :disabled="!styleBusy" location="bottom">
        <template #activator="{ props: activator }">
          <div v-bind="activator" class="mt-2" data-testid="setting-input-style-area">
            <v-select
              :label="t('settings.input.style')"
              :items="styles"
              :model-value="style.state.value"
              :loading="!!styleBusy"
              :disabled="!!styleBusy"
              :messages="styleMessages"
              :error-messages="styleErrors"
              variant="outlined"
              data-testid="setting-input-style"
              @update:model-value="chooseStyle"
            >
              <template #message="{ message }">
                <span class="text-body-small">{{ message }}</span>
              </template>
            </v-select>
          </div>
        </template>
      </v-tooltip>
    </template>
  </div>
</template>
