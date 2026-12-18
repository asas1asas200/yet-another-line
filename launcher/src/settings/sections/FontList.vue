<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { mdiAlertOutline } from '@mdi/js'
import { failureText } from '../../composables/failureText'
import type { FontsState, LanguageFont } from '../../composables/fonts'

/**
 * The font that shows each language the application shows, emoji in one colour and emoji in
 * colour, as `ya-line fonts` reported it: loading while it runs, its failure when it failed. The
 * Display tab and the guide's Languages page show it alike.
 */
const props = defineProps<{ fonts: FontsState }>()
const { t, te } = useI18n()

function languageName(id: string): string {
  const key = `settings.display.languages.${id}`
  return te(key) ? t(key) : id
}

/** What shows the language, in a few words. */
function fontOf(font: LanguageFont): string {
  const colour = font.language === 'emoji-colour'
  if (font.covered === 'yes') {
    const family = font.family ?? t('settings.unknown')
    if (colour) return t('settings.display.colourEmojiFont', { family })
    return font.language === 'emoji' ? t('settings.display.emojiFont', { family }) : family
  }
  if (font.covered === 'no') {
    if (colour) return t('settings.display.noColourEmojiFont')
    return font.language === 'emoji'
      ? t('settings.display.noEmojiFont')
      : t('settings.display.noFont')
  }
  if (font.covered === 'unavailable') return t('settings.display.colourEmojiUnavailable')
  return t('settings.unknown')
}

const rows = computed(() => [
  ...props.fonts.languages,
  ...(props.fonts.emoji === undefined ? [] : [props.fonts.emoji]),
  ...(props.fonts.emojiColour === undefined ? [] : [props.fonts.emojiColour]),
])
</script>

<template>
  <p v-if="fonts.loading" class="text-body-medium" data-testid="fonts-loading">
    {{ t('settings.loading') }}
  </p>
  <v-alert
    v-else-if="fonts.failure"
    type="error"
    variant="tonal"
    density="compact"
    data-testid="fonts-failure"
  >
    {{ failureText(fonts.failure, t, te) }}
  </v-alert>
  <v-table v-else density="compact" data-testid="fonts">
    <tbody>
      <tr v-for="font in rows" :key="font.language" :data-testid="`font-${font.language}`">
        <td class="ps-0 text-no-wrap">{{ languageName(font.language) }}</td>
        <td>
          <v-icon
            v-if="font.covered === 'no'"
            :icon="mdiAlertOutline"
            color="warning"
            size="small"
            class="me-1"
          />
          {{ fontOf(font) }}
        </td>
      </tr>
    </tbody>
  </v-table>
</template>
