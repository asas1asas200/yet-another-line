<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import type { Folders, SharedFolder } from '../../composables/folders'

/**
 * Windows' personal folders, each the Host's own while shared and a folder of the application's
 * own otherwise, as `ya-line folders` reported them, each with its switch and a sentence on what it
 * is now. The Files tab shows them, and so does the guide's Shared folders page.
 */
const props = defineProps<{ folders: Folders }>()
const { t } = useI18n()

const personal = computed(() =>
  (props.folders.state.folders ?? []).filter((f) => f.kind !== 'drive'),
)

/** What a personal folder is now, in sentences: where it leads, and where files from before went. */
function about(folder: SharedFolder): string[] {
  const kept =
    folder.kept.length > 0 ? [t('settings.files.kept', { names: folder.kept.join('”, “') })] : []
  if (!folder.shared) return [t('settings.files.notShared'), ...kept]
  if (folder.host === '') return [t('settings.files.notLocated'), ...kept]
  if (!folder.answers) return [t('settings.files.noAnswer', { path: folder.host }), ...kept]
  if (!folder.exists) return [t('settings.files.missing', { path: folder.host }), ...kept]
  if (folder.refused === 'root') return [t('settings.files.refusedRoot'), ...kept]
  if (folder.refused === 'prefix') {
    return [t('settings.files.refusedPrefix', { path: folder.host }), ...kept]
  }
  return [folder.host, ...kept]
}

/** Why the switches cannot be used now, or '' when they can. */
const busy = computed(() => {
  if (props.folders.state.loading) return t('settings.loading')
  return props.folders.state.saving ? t('settings.saving') : ''
})
</script>

<template>
  <v-tooltip :text="busy" :disabled="!busy" location="bottom">
    <template #activator="{ props: activator }">
      <div v-bind="activator" data-testid="personal-folders">
        <!-- Each switch keeps room below it, so that a sentence that wraps does not reach the next
             switch; the sentence takes the small body text's line height, as CJK glyphs need. -->
        <v-switch
          v-for="folder in personal"
          :key="folder.kind"
          :label="t(`settings.files.personal.${folder.kind}`)"
          :model-value="folder.shared"
          :messages="about(folder)"
          :disabled="!!busy"
          color="primary"
          density="compact"
          class="mb-2"
          :data-testid="`folder-${folder.kind}`"
          @update:model-value="(value) => folders.share(folder.kind, !!value)"
        >
          <template #message="{ message }">
            <span class="text-body-small">{{ message }}</span>
          </template>
        </v-switch>
      </div>
    </template>
  </v-tooltip>
</template>
