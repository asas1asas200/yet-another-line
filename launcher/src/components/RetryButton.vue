<script setup lang="ts">
import { useI18n } from 'vue-i18n'

/** Try again, which waits while `held` says why; '' when nothing holds it. */
defineProps<{ held: string }>()
const emit = defineEmits<{ press: [] }>()
const { t } = useI18n()
</script>

<template>
  <v-tooltip :text="held" :disabled="!held" location="top">
    <template #activator="{ props: activator }">
      <span v-bind="activator" class="d-inline-block" data-testid="retry-area">
        <v-btn
          color="primary"
          variant="tonal"
          :disabled="!!held"
          data-testid="retry"
          @click="emit('press')"
        >
          {{ t('action.retry') }}
        </v-btn>
      </span>
    </template>
  </v-tooltip>
</template>
