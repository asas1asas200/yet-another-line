<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { mdiDownloadOutline, mdiPencilOutline } from '@mdi/js'
import type { Adapter } from '../adapter/types'
import { failureText } from '../composables/failureText'
import { fontsFor, neededOffers, type FontOffer } from '../composables/fonts'
import { createSetting } from '../composables/setting'
import { formatBytes } from '../format/bytes'
import FontList from '../settings/sections/FontList.vue'
import FontOffers from '../settings/sections/FontOffers.vue'
import LocaleSetting from '../settings/sections/LocaleSetting.vue'

/**
 * Languages: first the application's language and region, the General tab's choice
 * (`environment.default.locale`), its value with Change and one sentence: before the application is
 * installed, that LINE takes its language from it at its first start, which is why it is asked here;
 * once installed, the General tab's sentence. Then the font that shows each language and emoji, as
 * `ya-line fonts` reports it. Before the application is installed, the fonts ya-line will download
 * for what no font covers, each with its size and licence, while `fonts.download` is on; Change
 * shows that switch. Once it is installed, the Display tab's offers, each downloaded with its
 * button.
 */
const props = defineProps<{
  adapter: Adapter
  installed: boolean
  status: Record<string, string>
}>()
const { t, te, locale } = useI18n()
const fonts = fontsFor(props.adapter)
const download = createSetting(props.adapter, 'fonts.download')
const changing = ref(false)
const changingLocale = ref(false)

function languageName(id: string): string {
  const key = `settings.display.languages.${id}`
  return te(key) ? t(key) : id
}

const needed = computed(() => neededOffers(fonts.state))
/** Every language and emoji the offers would cover, as the window's language lists them. */
const uncovered = computed(() =>
  new Intl.ListFormat(locale.value, { type: 'conjunction' }).format(
    needed.value.flatMap(({ covers }) => covers.map(languageName)),
  ),
)

function detailsOf(offer: FontOffer): string {
  const size =
    offer.size === undefined ? t('settings.unknown') : formatBytes(offer.size, locale.value)
  return t('settings.display.offerDetails', { size, licence: offer.licence })
}

/** Why the switch cannot be used now, or '' when it can. */
const busy = computed(() => {
  if (download.state.loading) return t('settings.loading')
  if (download.state.saving) return t('settings.saving')
  return download.state.value === undefined ? t('settings.unknown') : ''
})
const errors = computed(() =>
  download.state.failure ? [failureText(download.state.failure, t, te)] : [],
)

async function choose(on: boolean | null): Promise<void> {
  await download.change(on ? 'true' : 'false')
}

onMounted(() => {
  void fonts.load()
  void download.load()
})
// As the Display tab does: emoji show in colour only on a Runtime that draws them.
watch(
  () => props.status['runtime.capabilities'],
  () => void fonts.load(),
)
</script>

<template>
  <div data-testid="guide-languages">
    <div class="mb-6">
      <LocaleSetting
        :adapter="adapter"
        :summary="!changingLocale"
        :hint="installed ? undefined : t('guide.languages.locale')"
      />
      <v-btn
        v-if="!changingLocale"
        class="mt-2"
        variant="tonal"
        :prepend-icon="mdiPencilOutline"
        data-testid="guide-change-locale"
        @click="changingLocale = true"
      >
        {{ t('guide.change') }}
      </v-btn>
    </div>

    <p class="text-body-medium mb-2">{{ t('guide.languages.hint') }}</p>
    <FontList :fonts="fonts.state" />

    <FontOffers v-if="installed" :fonts="fonts.state" :download="fonts.download" />
    <template v-else-if="!fonts.state.loading && needed.length > 0">
      <template v-if="download.state.value === 'true'">
        <div
          v-for="{ offer } in needed"
          :key="offer.id"
          class="d-flex mt-4"
          style="gap: 12px"
          data-testid="guide-font-download"
          :data-offer="offer.id"
        >
          <v-icon :icon="mdiDownloadOutline" />
          <div>
            <div class="text-body-medium">
              {{ t('guide.languages.willDownload', { name: offer.name }) }}
            </div>
            <div class="text-body-small" data-testid="offer-details">{{ detailsOf(offer) }}</div>
            <div v-if="offer.attribution" class="text-body-small" data-testid="offer-attribution">
              {{ offer.attribution }}
            </div>
          </div>
        </div>
      </template>
      <p
        v-else-if="download.state.value === 'false'"
        class="text-body-medium mt-4"
        data-testid="guide-fonts-not-downloaded"
      >
        {{ t('guide.languages.notDownloaded', { languages: uncovered }) }}
      </p>

      <v-tooltip v-if="changing" :text="busy" :disabled="!busy" location="bottom">
        <template #activator="{ props: activator }">
          <div v-bind="activator" class="mt-4" data-testid="setting-fonts-download-area">
            <v-switch
              :label="t('guide.languages.download')"
              :model-value="download.state.value === 'true'"
              :indeterminate="download.state.value === undefined"
              :loading="download.state.loading || download.state.saving"
              :disabled="!!busy"
              :messages="[t('guide.languages.downloadHint')]"
              :error-messages="errors"
              color="primary"
              data-testid="setting-fonts-download"
              @update:model-value="choose"
            >
              <template #message="{ message }">
                <span class="text-body-small">{{ message }}</span>
              </template>
            </v-switch>
          </div>
        </template>
      </v-tooltip>
      <v-btn
        v-else
        class="mt-2"
        variant="tonal"
        :prepend-icon="mdiPencilOutline"
        data-testid="guide-change-fonts"
        @click="changing = true"
      >
        {{ t('guide.change') }}
      </v-btn>
    </template>
  </div>
</template>
