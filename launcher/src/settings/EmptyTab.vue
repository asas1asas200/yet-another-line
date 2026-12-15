<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { mdiProgressClock } from '@mdi/js'

/** What a tab shows until a later version gives it content. */
const { t } = useI18n()
</script>

<template>
  <v-empty-state
    :icon="mdiProgressClock"
    :title="t('settings.empty.title')"
    :text="t('settings.empty.text')"
    data-testid="tab-empty"
  />
</template>
