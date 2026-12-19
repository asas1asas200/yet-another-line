<script setup lang="ts">
import { computed, onMounted } from 'vue'
import { useI18n } from 'vue-i18n'
import type { Adapter } from '../adapter/types'
import { failureText } from '../composables/failureText'
import { createSetting } from '../composables/setting'
import { createUpdate } from '../composables/update'

/**
 * Updates in the General settings (`docs/update.md`): the switch for the looks ya-line makes by
 * itself for a newer release (`update.check`), once a day and as this window opens while the
 * application does not run, with a sentence that says what a look asks and that it identifies
 * nobody; which AppImage an update downloads (`update.variant`); and Check now, which looks at once
 * (`ya-line update check`) and says what it found. A build of ya-line that looks on no release page
 * says so, and the controls stay disabled.
 */
const props = defineProps<{ adapter: Adapter }>()
const { t, te } = useI18n()

const checks = createSetting(props.adapter, 'update.check')
const variant = createSetting(props.adapter, 'update.variant')
const update = createUpdate(props.adapter)

/** This build of ya-line names no release page to look on. */
const unavailable = computed(() => update.state.check === 'unavailable')

/** Why the switch cannot be used now, or '' when it can. */
const busy = computed(() => {
  if (unavailable.value) return t('settings.general.updateUnavailable')
  if (checks.state.loading) return t('settings.loading')
  if (checks.state.saving) return t('settings.saving')
  return checks.state.value === undefined ? t('settings.unknown') : ''
})
const messages = computed(() => {
  if (unavailable.value) return [t('settings.general.updateUnavailable')]
  if (checks.state.loading) return [t('settings.loading')]
  return [t('settings.general.updateHint')]
})
const errors = computed(() =>
  checks.state.failure ? [failureText(checks.state.failure, t, te)] : [],
)

/** The kinds of AppImage an update can download, in the window's language. */
const variants = computed(() =>
  ['same', 'plain', 'full'].map((value) => ({
    value,
    title: t(`settings.general.updateVariants.${value}`),
  })),
)
const variantBusy = computed(() => {
  if (unavailable.value) return t('settings.general.updateUnavailable')
  if (variant.state.loading) return t('settings.loading')
  if (variant.state.saving) return t('settings.saving')
  return variant.state.value === undefined ? t('settings.unknown') : ''
})
const variantErrors = computed(() =>
  variant.state.failure ? [failureText(variant.state.failure, t, te)] : [],
)

/** Why Check now cannot be used now, or '' when it can. */
const checkWhy = computed(() => {
  if (unavailable.value) return t('settings.general.updateUnavailable')
  if (update.state.loading) return t('settings.loading')
  return update.state.checking ? t('action.why.wait') : ''
})

/** What the last Check now found, in words; '' when there is nothing to say. */
const outcome = computed(() => {
  if (update.state.outcome !== 'received') return ''
  return update.state.newer === 'yes'
    ? t('settings.general.updateOutcome.newer', { version: update.state.newest ?? '' })
    : t('settings.general.updateOutcome.latest')
})
const failure = computed(() =>
  update.state.failure ? failureText(update.state.failure, t, te) : '',
)

async function toggle(on: boolean | null): Promise<void> {
  await checks.change(on ? 'true' : 'false')
}

onMounted(() => {
  void checks.load()
  void variant.load()
  void update.load()
})
</script>

<template>
  <div data-testid="update">
    <v-tooltip :text="busy" :disabled="!busy" location="bottom">
      <template #activator="{ props: activator }">
        <div v-bind="activator" data-testid="setting-update-area">
          <v-switch
            :label="t('settings.general.update')"
            :model-value="checks.state.value === 'true'"
            :indeterminate="checks.state.value === undefined"
            :loading="checks.state.loading || checks.state.saving"
            :disabled="!!busy"
            :messages="messages"
            :error-messages="errors"
            color="primary"
            data-testid="setting-update"
            @update:model-value="toggle"
          >
            <template #message="{ message }">
              <span class="text-body-small">{{ message }}</span>
            </template>
          </v-switch>
        </div>
      </template>
    </v-tooltip>
    <v-tooltip :text="variantBusy" :disabled="!variantBusy" location="bottom">
      <template #activator="{ props: activator }">
        <div v-bind="activator" class="mt-2" data-testid="setting-update-variant-area">
          <v-select
            :label="t('settings.general.updateVariant')"
            :items="variants"
            :model-value="variant.state.value"
            :loading="variant.state.loading || variant.state.saving"
            :disabled="!!variantBusy"
            :error-messages="variantErrors"
            density="comfortable"
            data-testid="setting-update-variant"
            @update:model-value="(value: string) => variant.change(value)"
          />
        </div>
      </template>
    </v-tooltip>
    <div class="d-flex align-center flex-wrap ga-3 mt-2">
      <v-tooltip :text="checkWhy" :disabled="!checkWhy" location="bottom">
        <template #activator="{ props: activator }">
          <span v-bind="activator" data-testid="update-check-area">
            <v-btn
              variant="tonal"
              color="primary"
              :loading="update.state.checking"
              :disabled="!!checkWhy"
              data-testid="update-check"
              @click="update.check()"
            >
              {{
                update.state.checking
                  ? t('settings.general.updateChecking')
                  : t('settings.general.updateCheck')
              }}
            </v-btn>
          </span>
        </template>
      </v-tooltip>
    </div>
    <div v-if="outcome" class="text-body-small mt-2" data-testid="update-outcome">
      {{ outcome }}
    </div>
    <v-alert
      v-if="failure"
      type="error"
      variant="tonal"
      density="compact"
      class="mt-2"
      data-testid="update-check-error"
    >
      {{ failure }}
    </v-alert>
  </div>
</template>
