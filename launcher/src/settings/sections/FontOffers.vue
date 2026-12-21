<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import ProgressLine from '../../components/ProgressLine.vue'
import { failureText } from '../../composables/failureText'
import { neededOffers, restartKey, type FontOffer, type FontsState } from '../../composables/fonts'
import { awaitsRestart } from '../../composables/setting'
import { formatBytes } from '../../format/bytes'

/**
 * For each language no font covers, and for emoji, the open-licence font ya-line offers to download
 * into the Environment, with its size, its licence, the credit it asks for and Download, as
 * `ya-line fonts` reported them. The Display tab shows them, and so does the guide's Languages page
 * for an application installed already.
 */
const props = defineProps<{
  fonts: FontsState
  /** Downloads an offer; resolves to whether it was downloaded. */
  download: (offer: string) => Promise<boolean>
}>()
const { t, te, locale } = useI18n()

function languageName(id: string): string {
  const key = `settings.display.languages.${id}`
  return te(key) ? t(key) : id
}

/**
 * The offers for what no font covers, languages and emoji, each once, with what it covers; none
 * while ya-line looks at the fonts again.
 */
const needed = computed(() =>
  (props.fonts.loading ? [] : neededOffers(props.fonts)).map(({ offer, covers }) => ({
    offer,
    languages: covers.map(languageName),
  })),
)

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
const busy = computed(() => (props.fonts.downloading ? t('settings.display.downloading') : ''))

/** Whether a font downloaded while the application ran waits for it to restart. */
const restart = computed(() =>
  props.fonts.offers.some((offer) => awaitsRestart(restartKey(offer.id))),
)
</script>

<template>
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
          :disabled="!busy || fonts.downloading === offer.id"
          location="bottom"
        >
          <template #activator="{ props: activator }">
            <div v-bind="activator" class="d-inline-block" data-testid="offer-download-area">
              <v-btn
                color="primary"
                variant="tonal"
                :loading="fonts.downloading === offer.id"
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
      <p v-if="offer.attribution" class="text-body-small mt-2" data-testid="offer-attribution">
        {{ offer.attribution }}
      </p>
      <ProgressLine
        v-if="fonts.downloading === offer.id && fonts.progress"
        :progress="fonts.progress"
        class="mt-2"
      />
    </v-alert>
    <v-alert
      v-if="fonts.downloadFailure?.offer === offer.id"
      type="error"
      variant="tonal"
      density="compact"
      class="mt-2"
      data-testid="offer-failure"
    >
      {{ failureText(fonts.downloadFailure.failure, t, te) }}
    </v-alert>
  </template>
</template>
