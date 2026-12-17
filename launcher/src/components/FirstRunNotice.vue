<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { mdiInformationOutline, mdiOpenInNew } from '@mdi/js'
import type { Notice } from '../composables/notice'
import ErrorAlert from './ErrorAlert.vue'

/**
 * The first-run notice (`docs/notice.md`): what yal is, in four short sentences, with a way to the
 * terms of use and one acknowledgement. The main view shows it while the status says it is not
 * acknowledged; until then nothing can be installed. An acknowledgement that could not be recorded
 * says why, and the button stays, to try again.
 */
const props = defineProps<{ notice: Notice }>()
const { t, locale } = useI18n()
</script>

<template>
  <v-alert
    type="info"
    variant="tonal"
    :icon="mdiInformationOutline"
    :title="t('notice.title')"
    data-testid="notice"
  >
    <p class="mt-1" data-testid="notice-text">{{ t('notice.text') }}</p>
    <div class="d-flex flex-wrap align-center mt-3" style="gap: 12px">
      <v-btn
        color="primary"
        variant="flat"
        :loading="props.notice.state.acknowledging"
        data-testid="notice-acknowledge"
        @click="props.notice.acknowledge()"
      >
        {{ t('notice.acknowledge') }}
      </v-btn>
      <v-btn
        color="primary"
        variant="text"
        :append-icon="mdiOpenInNew"
        data-testid="notice-terms"
        @click="props.notice.openTerms(locale)"
      >
        {{ t('notice.terms') }}
      </v-btn>
    </div>
    <ErrorAlert
      v-if="props.notice.state.failure"
      class="mt-3"
      :error="props.notice.state.failure"
      testid="notice-acknowledge-failed"
    />
    <div
      v-else-if="props.notice.state.failed"
      class="text-body-medium mt-3"
      data-testid="notice-acknowledge-failed"
    >
      {{ t('error.noYal') }}
    </div>
    <ErrorAlert
      v-if="props.notice.state.openFailure"
      class="mt-3"
      :error="props.notice.state.openFailure"
      testid="notice-terms-failed"
    />
  </v-alert>
</template>
