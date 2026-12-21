<script setup lang="ts">
import { computed, onMounted, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import type { Adapter } from '../../adapter/types'
import { failureText } from '../../composables/failureText'
import { createSetting } from '../../composables/setting'
import { LOCALES, resolveLocale, setLocale, systemLanguages } from '../../i18n'

/**
 * The window's language (`general.language`): the system's, English, Traditional Chinese or
 * Japanese; a change takes effect in the whole window at once, and so does one made elsewhere, as by
 * a Wipe that removed the settings, once the value is read again. The General tab shows the choice;
 * the guide's Welcome page shows the value in one line (`summary`) until Change asks for the
 * choice.
 */
const props = defineProps<{ adapter: Adapter; summary?: boolean }>()
const { t, te } = useI18n()
const setting = createSetting(props.adapter, 'general.language')

const LANGUAGES = ['system', ...LOCALES] as const
const languages = computed(() =>
  LANGUAGES.map((value) => ({ value, title: t(`settings.general.languages.${value}`) })),
)
/** The value in words: the choice's title, loading while it is read. */
const named = computed(() => {
  if (setting.state.loading) return t('settings.loading')
  return (
    languages.value.find((item) => item.value === setting.state.value)?.title ??
    t('settings.unknown')
  )
})

/** Why the select cannot be used now, or '' when it can. */
const busy = computed(() => {
  if (setting.state.loading) return t('settings.loading')
  return setting.state.saving ? t('settings.saving') : ''
})
const messages = computed(() => {
  if (setting.state.loading) return [t('settings.loading')]
  return setting.state.restart ? [t('settings.restart')] : []
})
const errors = computed(() =>
  setting.state.failure ? [failureText(setting.state.failure, t, te)] : [],
)

watch(
  () => setting.state.value,
  (value) => {
    if (value !== undefined) setLocale(resolveLocale(value, systemLanguages()))
  },
)

async function choose(value: string): Promise<void> {
  await setting.change(value)
}

onMounted(() => {
  void setting.load()
})
</script>

<template>
  <p v-if="summary" class="text-body-medium" data-testid="setting-language-summary">
    {{ t('guide.valueOf', { name: t('settings.general.language'), value: named }) }}
  </p>
  <v-tooltip v-else :text="busy" :disabled="!busy" location="bottom">
    <template #activator="{ props: activator }">
      <div v-bind="activator" data-testid="setting-language-area">
        <v-select
          :label="t('settings.general.language')"
          :items="languages"
          :model-value="setting.state.value"
          :loading="!!busy"
          :disabled="!!busy"
          :messages="messages"
          :error-messages="errors"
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
</template>
