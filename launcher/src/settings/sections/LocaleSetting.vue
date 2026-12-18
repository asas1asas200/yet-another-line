<script setup lang="ts">
import { computed, onMounted } from 'vue'
import { useI18n } from 'vue-i18n'
import type { Adapter } from '../../adapter/types'
import { failureText } from '../../composables/failureText'
import { createSetting } from '../../composables/setting'

/**
 * The application's language and region (`environment.default.locale`, ticket 38): the system's
 * locale, or one of the locales offered, each named in its own language and by the locale's name.
 * A locale chosen another way, such as with `ya-line config set`, shows by its name. A sentence says
 * what it changes and that it takes effect when the application starts again; a change made while
 * the application runs also says so beside the control until it has stopped. The General tab shows
 * it.
 */
const props = defineProps<{ adapter: Adapter }>()
const { t, te } = useI18n()
const setting = createSetting(props.adapter, 'environment.default.locale')

/** The locales offered, each with the language it is written in, which names it. */
const OFFERED: readonly { value: string; language: string }[] = [
  { value: 'en_US.UTF-8', language: 'en' },
  { value: 'ja_JP.UTF-8', language: 'ja' },
  { value: 'zh_TW.UTF-8', language: 'zh-TW' },
  { value: 'zh_CN.UTF-8', language: 'zh-CN' },
  { value: 'ko_KR.UTF-8', language: 'ko' },
  { value: 'th_TH.UTF-8', language: 'th' },
  { value: 'id_ID.UTF-8', language: 'id' },
]

const items = computed(() => {
  const offered = [
    { value: 'system', title: t('settings.general.locales.system') },
    ...OFFERED.map(({ value, language }) => ({
      value,
      title: `${t(`settings.general.locales.${language}`)} (${value})`,
    })),
  ]
  const current = setting.state.value
  if (current !== undefined && !offered.some((item) => item.value === current)) {
    offered.push({ value: current, title: current })
  }
  return offered
})

/** Why the select cannot be used now, or '' when it can. */
const busy = computed(() => {
  if (setting.state.loading) return t('settings.loading')
  return setting.state.saving ? t('settings.saving') : ''
})
/** What the setting changes, and, once changed while the application runs, that it waits. */
const messages = computed(() => {
  if (setting.state.loading) return [t('settings.loading')]
  return [
    t('settings.general.localeHint'),
    ...(setting.state.restart ? [t('settings.restart')] : []),
  ]
})
const errors = computed(() =>
  setting.state.failure ? [failureText(setting.state.failure, t, te)] : [],
)

async function choose(value: string): Promise<void> {
  await setting.change(value)
}

onMounted(() => {
  void setting.load()
})
</script>

<template>
  <v-tooltip :text="busy" :disabled="!busy" location="bottom">
    <template #activator="{ props: activator }">
      <div v-bind="activator" data-testid="setting-locale-area">
        <v-select
          :label="t('settings.general.locale')"
          :items="items"
          :model-value="setting.state.value"
          :loading="!!busy"
          :disabled="!!busy"
          :messages="messages"
          :error-messages="errors"
          variant="outlined"
          data-testid="setting-locale"
          @update:model-value="choose"
        >
          <template #message="{ message }">
            <span class="text-body-small">{{ message }}</span>
          </template>
        </v-select>
      </div>
    </template>
  </v-tooltip>
</template>
