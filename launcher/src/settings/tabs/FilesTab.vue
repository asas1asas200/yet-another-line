<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { mdiDelete } from '@mdi/js'
import type { Adapter } from '../../adapter/types'
import { failureText } from '../../composables/failureText'
import { createFolders, type SharedFolder } from '../../composables/folders'
import PersonalFolders from '../sections/PersonalFolders.vue'
import { createSetting } from '../../composables/setting'

/**
 * Files: the Shared folders. Windows' personal folders, each the Host's own while shared and a
 * folder of the application's own otherwise, and further folders shared as drives, with add and
 * remove. One sentence says this is tidiness, not a security boundary. A change reaches a running
 * application when it restarts. The guide's Shared folders page shows the same personal folders.
 * Then how a folder the application opens is shown (`folders.open_with`): in the desktop's file
 * manager, in Wine's own file browser, or by a command (`folders.open_command`), which a running
 * application uses from its next folder on. Then how a file the application opens is opened
 * (`files.open_with`), and whose file dialogs it shows (`folders.dialogs`): the desktop's own file
 * chooser or Wine's own dialog, from its next start on.
 *
 * Enter in a field does as the button beside it, when it is pressed: of one that accepts what an
 * input method composed, WebKitGTK gives the page the release alone as Enter.
 */
// `status` is the settings' for every tab; Files does not read it.
const props = defineProps<{ adapter: Adapter; status?: Record<string, string> }>()
const { t, te } = useI18n()

const folders = createFolders(props.adapter)
const newPath = ref('')

const drives = computed(() => (folders.state.folders ?? []).filter((f) => f.kind === 'drive'))

/** What a drive is now: its folder, or why the application has no drive for it. */
function aboutDrive(drive: SharedFolder): string {
  if (!drive.answers) return t('settings.files.driveNoAnswer', { path: drive.host })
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

/** A path ya-line would take: absolute, on one line, and not the Host's root. */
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

const openWith = createSetting(props.adapter, 'folders.open_with')
const filesOpenWith = createSetting(props.adapter, 'files.open_with')

const FILE_MODES = ['native', 'wine'] as const
const fileModes = computed(() =>
  FILE_MODES.map((value) => ({ value, title: t(`settings.files.fileModes.${value}`) })),
)
/** Why the choice for files cannot be changed now, or '' when it can. */
const filesBusy = computed(() => {
  if (filesOpenWith.state.loading) return t('settings.loading')
  return filesOpenWith.state.saving ? t('settings.saving') : ''
})
const filesMessages = computed(() => {
  const mode = filesOpenWith.state.value
  if (filesOpenWith.state.loading || mode === undefined) return [t('settings.loading')]
  return [
    ...((FILE_MODES as readonly string[]).includes(mode)
      ? [t(`settings.files.fileHints.${mode}`)]
      : []),
    ...(filesOpenWith.state.restart ? [t('settings.restart')] : []),
  ]
})
const filesErrors = computed(() =>
  filesOpenWith.state.failure ? [failureText(filesOpenWith.state.failure, t, te)] : [],
)
const dialogs = createSetting(props.adapter, 'folders.dialogs')

const DIALOG_MODES = ['native', 'wine'] as const
const dialogModes = computed(() =>
  DIALOG_MODES.map((value) => ({ value, title: t(`settings.files.dialogModes.${value}`) })),
)
/** Why the choice of dialogs cannot be changed now, or '' when it can. */
const dialogsBusy = computed(() => {
  if (dialogs.state.loading) return t('settings.loading')
  return dialogs.state.saving ? t('settings.saving') : ''
})
const dialogsMessages = computed(() => {
  const mode = dialogs.state.value
  if (dialogs.state.loading || mode === undefined) return [t('settings.loading')]
  return [
    ...((DIALOG_MODES as readonly string[]).includes(mode)
      ? [t(`settings.files.dialogHints.${mode}`)]
      : []),
    ...(dialogs.state.restart ? [t('settings.restart')] : []),
  ]
})
const dialogsErrors = computed(() =>
  dialogs.state.failure ? [failureText(dialogs.state.failure, t, te)] : [],
)
const openCommand = createSetting(props.adapter, 'folders.open_command')

const OPEN_MODES = ['native', 'wine', 'command'] as const
const openModes = computed(() =>
  OPEN_MODES.map((value) => ({ value, title: t(`settings.files.openModes.${value}`) })),
)

/** Why the choice cannot be changed now, or '' when it can. */
const openBusy = computed(() => {
  if (openWith.state.loading) return t('settings.loading')
  return openWith.state.saving ? t('settings.saving') : ''
})
const openMessages = computed(() => {
  const mode = openWith.state.value
  if (openWith.state.loading || mode === undefined) return [t('settings.loading')]
  return (OPEN_MODES as readonly string[]).includes(mode)
    ? [t(`settings.files.openHints.${mode}`)]
    : []
})
const openErrors = computed(() =>
  openWith.state.failure ? [failureText(openWith.state.failure, t, te)] : [],
)

/** The command as typed, which ya-line takes once saved. */
const command = ref('')
watch(
  () => openCommand.state.value,
  (value) => {
    if (value !== undefined) command.value = value
  },
  { immediate: true },
)
const commandBusy = computed(() => {
  if (openCommand.state.loading) return t('settings.loading')
  return openCommand.state.saving ? t('settings.saving') : ''
})
const commandMessages = computed(() =>
  openCommand.state.value === ''
    ? [t('settings.files.commandNone'), t('settings.files.commandHint')]
    : [t('settings.files.commandHint')],
)
const commandErrors = computed(() =>
  openCommand.state.failure ? [failureText(openCommand.state.failure, t, te)] : [],
)
/** Why Save cannot be pressed now, or '' when it can. */
const saveReason = computed(
  () =>
    commandBusy.value ||
    (command.value === openCommand.state.value ? t('settings.files.saveNeedsChange') : ''),
)

async function saveCommand(): Promise<void> {
  if (!saveReason.value) await openCommand.change(command.value)
}

onMounted(() => {
  void folders.load()
  void openWith.load()
  void filesOpenWith.load()
  void dialogs.load()
  void openCommand.load()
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
      <PersonalFolders :folders="folders" />

      <h3 class="text-title-small mt-6 mb-2">{{ t('settings.files.drives') }}</h3>
      <p v-if="drives.length === 0" class="text-body-medium" data-testid="drives-none">
        {{ t('settings.files.noDrives') }}
      </p>
      <!-- Not of one line, the default, which cuts a sentence that says why there is no drive. -->
      <v-list v-else :lines="false" density="compact" data-testid="drives">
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
          @keydown.enter="!$event.isComposing && pathValid && !busy && add()"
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

    <h3 class="text-title-small mt-6 mb-4">{{ t('settings.files.opening') }}</h3>
    <v-tooltip :text="openBusy" :disabled="!openBusy" location="bottom">
      <template #activator="{ props: activator }">
        <div v-bind="activator" data-testid="setting-open-with-area">
          <v-select
            :label="t('settings.files.openWith')"
            :items="openModes"
            :model-value="openWith.state.value"
            :loading="!!openBusy"
            :disabled="!!openBusy"
            :messages="openMessages"
            :error-messages="openErrors"
            variant="outlined"
            data-testid="setting-open-with"
            @update:model-value="(value) => openWith.change(value)"
          >
            <!-- As in Notifications: a wrapped hint takes the small body text's line height. -->
            <template #message="{ message }">
              <span class="text-body-small">{{ message }}</span>
            </template>
          </v-select>
        </div>
      </template>
    </v-tooltip>
    <div
      v-if="openWith.state.value === 'command'"
      class="d-flex align-start mt-4"
      style="gap: 8px"
      data-testid="open-command"
    >
      <v-text-field
        v-model="command"
        :label="t('settings.files.command')"
        :messages="commandMessages"
        :error-messages="commandErrors"
        :disabled="!!commandBusy"
        density="compact"
        data-testid="setting-open-command"
        @keydown.enter="!$event.isComposing && saveCommand()"
      >
        <template #message="{ message }">
          <span class="text-body-small">{{ message }}</span>
        </template>
      </v-text-field>
      <v-tooltip :text="saveReason" :disabled="!saveReason" location="bottom">
        <template #activator="{ props: activator }">
          <span v-bind="activator" data-testid="open-command-save-area">
            <v-btn
              color="primary"
              variant="tonal"
              :disabled="!!saveReason"
              :loading="openCommand.state.saving"
              data-testid="open-command-save"
              @click="saveCommand"
            >
              {{ t('settings.files.save') }}
            </v-btn>
          </span>
        </template>
      </v-tooltip>
    </div>

    <h3 class="text-title-small mt-6 mb-4">{{ t('settings.files.openingFiles') }}</h3>
    <v-tooltip :text="filesBusy" :disabled="!filesBusy" location="bottom">
      <template #activator="{ props: activator }">
        <div v-bind="activator" data-testid="setting-files-open-with-area">
          <v-select
            :label="t('settings.files.filesOpenWith')"
            :items="fileModes"
            :model-value="filesOpenWith.state.value"
            :loading="!!filesBusy"
            :disabled="!!filesBusy"
            :messages="filesMessages"
            :error-messages="filesErrors"
            variant="outlined"
            data-testid="setting-files-open-with"
            @update:model-value="(value) => filesOpenWith.change(value)"
          >
            <template #message="{ message }">
              <span class="text-body-small">{{ message }}</span>
            </template>
          </v-select>
        </div>
      </template>
    </v-tooltip>

    <h3 class="text-title-small mt-6 mb-4">{{ t('settings.files.dialogs') }}</h3>
    <v-tooltip :text="dialogsBusy" :disabled="!dialogsBusy" location="bottom">
      <template #activator="{ props: activator }">
        <div v-bind="activator" data-testid="setting-dialogs-area">
          <v-select
            :label="t('settings.files.dialogsLabel')"
            :items="dialogModes"
            :model-value="dialogs.state.value"
            :loading="!!dialogsBusy"
            :disabled="!!dialogsBusy"
            :messages="dialogsMessages"
            :error-messages="dialogsErrors"
            variant="outlined"
            data-testid="setting-dialogs"
            @update:model-value="(value) => dialogs.change(value)"
          >
            <template #message="{ message }">
              <span class="text-body-small">{{ message }}</span>
            </template>
          </v-select>
        </div>
      </template>
    </v-tooltip>
  </div>
</template>
