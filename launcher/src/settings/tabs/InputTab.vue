<script setup lang="ts">
import { computed, onMounted } from 'vue'
import { useI18n } from 'vue-i18n'
import type { Adapter } from '../../adapter/types'
import { failureText } from '../../composables/failureText'
import { createInput } from '../../composables/input'
import { createSetting } from '../../composables/setting'

/**
 * Input: the input method the desktop runs, as yal found it, and the input method and the input
 * style Wine is set up for, each of which can be named instead of left to yal. A change reaches a
 * running application when it restarts.
 */
// `status` is the dialog's for every tab; Input does not read it.
const props = defineProps<{ adapter: Adapter; status?: Record<string, string> }>()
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

/** What Automatic stands for: what yal found, once it has said. */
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

/** What the desktop runs, in a sentence; empty until yal has said. */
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

// A change of either asks yal again, so that what the tab shows is what yal reports now.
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
  <div class="pa-6">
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
  </div>
</template>
