<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { mdiDelete } from '@mdi/js'
import type { Adapter } from '../../adapter/types'
import { failureText } from '../../composables/failureText'
import { createFolders, type SharedFolder } from '../../composables/folders'

/**
 * Files: the Shared folders. Windows' personal folders, each the Host's own while shared and a
 * folder of the application's own otherwise, and further folders shared as drives, with add and
 * remove. One sentence says this is tidiness, not a security boundary. A change reaches a running
 * application when it restarts.
 */
// `status` is the dialog's for every tab; Files does not read it.
const props = defineProps<{ adapter: Adapter; status?: Record<string, string> }>()
const { t, te } = useI18n()

const folders = createFolders(props.adapter)
const newPath = ref('')

const personal = computed(() => (folders.state.folders ?? []).filter((f) => f.kind !== 'drive'))
const drives = computed(() => (folders.state.folders ?? []).filter((f) => f.kind === 'drive'))

/** What a personal folder is now, in sentences: where it leads, and where files from before went. */
function about(folder: SharedFolder): string[] {
  const kept =
    folder.kept.length > 0 ? [t('settings.files.kept', { names: folder.kept.join('”, “') })] : []
  if (!folder.shared) return [t('settings.files.notShared'), ...kept]
  if (folder.host === '') return [t('settings.files.notLocated'), ...kept]
  if (!folder.exists) return [t('settings.files.missing', { path: folder.host }), ...kept]
  if (folder.refused === 'root') return [t('settings.files.refusedRoot'), ...kept]
  if (folder.refused === 'prefix') {
    return [t('settings.files.refusedPrefix', { path: folder.host }), ...kept]
  }
  return [folder.host, ...kept]
}

/** What a drive is now: its folder, or why the application has no drive for it. */
function aboutDrive(drive: SharedFolder): string {
  if (!drive.exists) return t('settings.files.driveMissing', { path: drive.host })
  if (drive.refused === 'root') return t('settings.files.driveRefusedRoot')
  if (drive.refused === 'prefix')
    return t('settings.files.driveRefusedPrefix', { path: drive.host })
  if (drive.prefix === 'other-link') return t('settings.files.driveTaken', { path: drive.host })
  return drive.host
}

/** Why the controls cannot be used now, or '' when they can. */
const busy = computed(() => {
  if (folders.state.loading) return t('settings.loading')
  return folders.state.saving ? t('settings.saving') : ''
})

const failure = computed(() =>
  folders.state.failure ? failureText(folders.state.failure, t, te) : '',
)

/** A path yal would take: absolute, on one line, and not the Host's root. */
const pathValid = computed(() => {
  const path = newPath.value
  const root = path.split('/').every((part) => part === '' || part === '.' || part === '..')
  return path.startsWith('/') && !/[\n\r]/.test(path) && !root
})

/** Why Add cannot be pressed now, or '' when it can. */
const addReason = computed(
  () => busy.value || (pathValid.value ? '' : t('settings.files.addNeedsPath')),
)

async function add(): Promise<void> {
  if (await folders.addDrive(newPath.value)) newPath.value = ''
}

onMounted(() => {
  void folders.load()
})
</script>

<template>
  <div class="pa-6">
    <p class="text-body-medium mb-4" data-testid="files-statement">
      {{ t('settings.files.statement') }}
    </p>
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

    <template v-if="folders.state.folders !== undefined">
      <v-tooltip :text="busy" :disabled="!busy" location="bottom">
        <template #activator="{ props: activator }">
          <div v-bind="activator">
            <v-switch
              v-for="folder in personal"
              :key="folder.kind"
              :label="t(`settings.files.personal.${folder.kind}`)"
              :model-value="folder.shared"
              :messages="about(folder)"
              :disabled="!!busy"
              color="primary"
              density="compact"
              :data-testid="`folder-${folder.kind}`"
              @update:model-value="(value) => folders.share(folder.kind, !!value)"
            />
          </div>
        </template>
      </v-tooltip>

      <h3 class="text-title-small mt-6 mb-2">{{ t('settings.files.drives') }}</h3>
      <p v-if="drives.length === 0" class="text-body-medium" data-testid="drives-none">
        {{ t('settings.files.noDrives') }}
      </p>
      <v-list v-else density="compact" data-testid="drives">
        <v-list-item
          v-for="drive in drives"
          :key="drive.letter"
          :title="`${(drive.letter ?? '').toUpperCase()}:`"
          :subtitle="aboutDrive(drive)"
          :data-testid="`drive-${drive.letter}`"
        >
          <template #append>
            <v-tooltip :text="busy || t('settings.files.remove')" location="bottom">
              <template #activator="{ props: activator }">
                <span v-bind="activator">
                  <v-btn
                    :icon="mdiDelete"
                    variant="text"
                    :disabled="!!busy"
                    :aria-label="t('settings.files.remove')"
                    :data-testid="`drive-${drive.letter}-remove`"
                    @click="folders.removeDrive(drive.letter ?? '')"
                  />
                </span>
              </template>
            </v-tooltip>
          </template>
        </v-list-item>
      </v-list>
      <div class="d-flex align-start mt-2" style="gap: 8px">
        <v-text-field
          v-model="newPath"
          :label="t('settings.files.path')"
          :hint="t('settings.files.pathHint')"
          density="compact"
          data-testid="drive-path"
          @keyup.enter="pathValid && !busy && add()"
        />
        <v-tooltip :text="addReason" :disabled="!addReason" location="bottom">
          <template #activator="{ props: activator }">
            <span v-bind="activator" data-testid="drive-add-area">
              <v-btn
                color="primary"
                variant="tonal"
                :disabled="!!addReason"
                data-testid="drive-add"
                @click="add"
              >
                {{ t('settings.files.add') }}
              </v-btn>
            </span>
          </template>
        </v-tooltip>
      </div>
      <p v-if="folders.state.restart" class="text-body-medium mt-4" data-testid="files-restart">
        {{ t('settings.restart') }}
      </p>
    </template>
  </div>
</template>
