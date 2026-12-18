<script setup lang="ts">
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { mdiCheckCircle, mdiOpenInNew, mdiPencilOutline } from '@mdi/js'
import type { Adapter } from '../adapter/types'
import ErrorAlert from '../components/ErrorAlert.vue'
import type { Notice } from '../composables/notice'
import LanguageSetting from '../settings/sections/LanguageSetting.vue'

/**
 * Welcome: the first-run notice (`docs/notice.md`) with its way to the terms of use, said done once
 * the status says it is acknowledged; and the window's language, with Change. The guide's forward
 * button records the acknowledgement.
 */
defineProps<{ adapter: Adapter; notice: Notice; acknowledged: boolean }>()
const { t, locale } = useI18n()
const changing = ref(false)
</script>

<template>
  <div data-testid="guide-welcome">
    <p class="text-body-medium" data-testid="notice-text">{{ t('notice.text') }}</p>
    <v-btn
      class="mt-2"
      variant="tonal"
      :append-icon="mdiOpenInNew"
      data-testid="notice-terms"
      @click="notice.openTerms(locale)"
    >
      {{ t('notice.terms') }}
    </v-btn>
    <ErrorAlert
      v-if="notice.state.openFailure"
      class="mt-2"
      :error="notice.state.openFailure"
      testid="notice-terms-failed"
    />
    <p v-if="acknowledged" class="text-body-medium mt-2" data-testid="guide-acknowledged">
      <v-icon :icon="mdiCheckCircle" color="success" size="small" class="me-1" />
      {{ t('guide.welcome.acknowledged') }}
    </p>
    <ErrorAlert
      v-if="notice.state.failure"
      class="mt-3"
      :error="notice.state.failure"
      testid="notice-acknowledge-failed"
    />
    <p
      v-else-if="notice.state.failed"
      class="text-body-medium mt-3"
      data-testid="notice-acknowledge-failed"
    >
      {{ t('error.noYaLine') }}
    </p>

    <div class="mt-6">
      <LanguageSetting :adapter="adapter" :summary="!changing" />
      <v-btn
        v-if="!changing"
        class="mt-1"
        variant="tonal"
        :prepend-icon="mdiPencilOutline"
        data-testid="guide-change-language"
        @click="changing = true"
      >
        {{ t('guide.change') }}
      </v-btn>
    </div>
  </div>
</template>
