<script setup lang="ts">
import { computed, onMounted } from 'vue'
import { useI18n } from 'vue-i18n'
import { mdiAlertOutline } from '@mdi/js'
import type { Adapter } from '../../adapter/types'
import ProgressLine from '../../components/ProgressLine.vue'
import { failureText } from '../../composables/failureText'
import { createFonts, restartKey, type FontOffer, type LanguageFont } from '../../composables/fonts'
import { awaitsRestart } from '../../composables/setting'
import { formatBytes } from '../../format/bytes'

/**
 * Display: the font that shows each language the application shows, and emoji, as `yal fonts`
 * reports it, and for a language no font covers, the open-licence font yal offers to download
 * into the Environment, with its size and licence. A download reaches a running application when
 * it restarts.
 */
// `status` is the dialog's for every tab; Display does not read it.
const props = defineProps<{ adapter: Adapter; status?: Record<string, string> }>()
const { t, te, locale } = useI18n()
const fonts = createFonts(props.adapter)

function languageName(id: string): string {
  const key = `settings.display.languages.${id}`
  return te(key) ? t(key) : id
}

/** What shows the language, in a few words. */
function fontOf(font: LanguageFont): string {
  if (font.covered === 'yes') {
    const family = font.family ?? t('settings.unknown')
    return font.language === 'emoji' ? t('settings.display.emojiFont', { family }) : family
  }
  if (font.covered === 'no') {
    return font.language === 'emoji'
      ? t('settings.display.noEmojiFont')
      : t('settings.display.noFont')
  }
  return t('settings.unknown')
}

const rows = computed(() => [
  ...fonts.state.languages,
  ...(fonts.state.emoji === undefined ? [] : [fonts.state.emoji]),
])

/** The offers for the languages no font covers, each once, with those languages. */
const needed = computed(() => {
  const byId = new Map(fonts.state.offers.map((offer) => [offer.id, offer]))
  const wanted = new Map<string, { offer: FontOffer; languages: string[] }>()
  for (const font of fonts.state.languages) {
    if (font.covered !== 'no' || font.offer === undefined) continue
    const offer = byId.get(font.offer)
    if (offer === undefined) continue
    const entry = wanted.get(offer.id) ?? { offer, languages: [] }
    entry.languages.push(languageName(font.language))
    wanted.set(offer.id, entry)
  }
  return [...wanted.values()]
})

function detailsOf(offer: FontOffer): string {
  const size =
    offer.size === undefined ? t('settings.unknown') : formatBytes(offer.size, locale.value)
  return t('settings.display.offerDetails', { size, licence: offer.licence })
}

/** A list of languages as the window's language writes one. */
function listOf(items: string[]): string {
  return new Intl.ListFormat(locale.value, { type: 'conjunction' }).format(items)
}

/** Why a download cannot start now, or '' when it can. */
const busy = computed(() => (fonts.state.downloading ? t('settings.display.downloading') : ''))

/** Whether a font downloaded while the application ran waits for it to restart. */
const restart = computed(() =>
  fonts.state.offers.some((offer) => awaitsRestart(restartKey(offer.id))),
)

async function download(offer: string): Promise<void> {
  await fonts.download(offer)
}

onMounted(() => {
  void fonts.load()
})
</script>

<template>
  <div class="pa-6">
    <p class="text-body-medium mb-2">{{ t('settings.display.fontsHint') }}</p>
    <p v-if="fonts.state.loading" class="text-body-medium" data-testid="fonts-loading">
      {{ t('settings.loading') }}
    </p>
    <v-alert
      v-else-if="fonts.state.failure"
      type="error"
      variant="tonal"
      density="compact"
      data-testid="fonts-failure"
    >
      {{ failureText(fonts.state.failure, t, te) }}
    </v-alert>
    <v-table v-else density="compact" data-testid="fonts">
      <tbody>
        <tr v-for="font in rows" :key="font.language" :data-testid="`font-${font.language}`">
          <td class="ps-0">{{ languageName(font.language) }}</td>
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
    <p v-if="restart" class="text-body-small mt-2" data-testid="fonts-restart">
      {{ t('settings.restart') }}
    </p>

    <template v-for="{ offer, languages } in needed" :key="offer.id">
      <v-alert
        type="warning"
        variant="tonal"
        density="compact"
        class="mt-4"
        :data-testid="`offer-${offer.id}`"
      >
        <div>
          {{ t('settings.display.offer', { languages: listOf(languages), name: offer.name }) }}
        </div>
        <div class="d-flex align-center ga-4 mt-2">
          <v-tooltip
            :text="busy"
            :disabled="!busy || fonts.state.downloading === offer.id"
            location="bottom"
          >
            <template #activator="{ props: activator }">
              <div v-bind="activator" class="d-inline-block" data-testid="offer-download-area">
                <v-btn
                  color="primary"
                  variant="flat"
                  :loading="fonts.state.downloading === offer.id"
                  :disabled="!!busy"
                  data-testid="offer-download"
                  @click="download(offer.id)"
                >
                  {{ t('settings.display.download') }}
                </v-btn>
              </div>
            </template>
          </v-tooltip>
          <span class="text-body-small" data-testid="offer-details">{{ detailsOf(offer) }}</span>
        </div>
        <ProgressLine
          v-if="fonts.state.downloading === offer.id && fonts.state.progress"
          :progress="fonts.state.progress"
          class="mt-2"
        />
      </v-alert>
      <v-alert
        v-if="fonts.state.downloadFailure?.offer === offer.id"
        type="error"
        variant="tonal"
        density="compact"
        class="mt-2"
        data-testid="offer-failure"
      >
        {{ failureText(fonts.state.downloadFailure.failure, t, te) }}
      </v-alert>
    </template>
  </div>
</template>
