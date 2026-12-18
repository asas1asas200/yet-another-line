<script setup lang="ts">
import { computed, onMounted } from 'vue'
import { useI18n } from 'vue-i18n'
import type { Adapter } from '../adapter/types'
import { failureText } from '../composables/failureText'
import { createFolders } from '../composables/folders'
import PersonalFolders from '../settings/sections/PersonalFolders.vue'

/**
 * Shared folders: the five personal folders, each with its switch, as the Files tab shows them,
 * under its one sentence on tidiness. A switch changed is written at once; folders shared as
 * drives stay in the Files tab.
 */
const props = defineProps<{ adapter: Adapter }>()
const { t, te } = useI18n()
const folders = createFolders(props.adapter)
const failure = computed(() =>
  folders.state.failure ? failureText(folders.state.failure, t, te) : '',
)

onMounted(() => {
  void folders.load()
})
</script>

<template>
  <div data-testid="guide-folders">
    <p class="text-body-medium mb-2">{{ t('guide.folders.text') }}</p>
    <v-alert
      v-if="failure"
      type="error"
      variant="tonal"
      density="compact"
      class="mb-4"
      data-testid="files-failure"
    >
      {{ failure }}
    </v-alert>
    <p
      v-if="folders.state.folders === undefined && folders.state.loading"
      data-testid="files-loading"
    >
      {{ t('settings.loading') }}
    </p>
    <PersonalFolders v-if="folders.state.folders !== undefined" :folders="folders" />
    <p class="text-body-small mt-4" data-testid="files-statement">
      {{ t('settings.files.statement') }}
    </p>
  </div>
</template>
