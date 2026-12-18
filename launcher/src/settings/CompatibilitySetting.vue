<script setup lang="ts">
import { computed, onMounted } from 'vue'
import { useI18n } from 'vue-i18n'
import type { Adapter } from '../adapter/types'
import { createCompatibility } from '../composables/compatibility'
import { failureText } from '../composables/failureText'
import { createSetting } from '../composables/setting'

/**
 * The Compatibility list in the General settings: the switch for its daily fetch
 * (`compatibility.fetch`), with a sentence that says what the fetch asks and that it identifies
 * nobody; the date of the list in use; and Check now, which fetches it at once
 * (`ya-line compatibility fetch`) and says what came of it. A build of ya-line that fetches no list
 * says so, and both controls stay disabled.
 */
const props = defineProps<{ adapter: Adapter }>()
const { t, te, locale } = useI18n()

const setting = createSetting(props.adapter, 'compatibility.fetch')
const list = createCompatibility(props.adapter)

/** This build of ya-line names no address to fetch from. */
const unavailable = computed(() => list.state.fetch === 'unavailable')

/** Why the switch cannot be used now, or '' when it can. */
const busy = computed(() => {
  if (unavailable.value) return t('settings.general.compatibilityUnavailable')
  if (setting.state.loading) return t('settings.loading')
  if (setting.state.saving) return t('settings.saving')
  return setting.state.value === undefined ? t('settings.unknown') : ''
})
const messages = computed(() => {
  // A build that fetches nothing says so, rather than what fetching would do.
  if (unavailable.value) return [t('settings.general.compatibilityUnavailable')]
  if (setting.state.loading) return [t('settings.loading')]
  return [t('settings.general.compatibilityHint')]
})
const errors = computed(() =>
  setting.state.failure ? [failureText(setting.state.failure, t, te)] : [],
)

/** Why Check now cannot be used now, or '' when it can. */
const checkWhy = computed(() => {
  if (unavailable.value) return t('settings.general.compatibilityUnavailable')
  if (list.state.loading || setting.state.loading) return t('settings.loading')
  if (list.state.checking) return t('action.why.wait')
  if (setting.state.value === 'false') return t('settings.general.compatibilityOff')
  return setting.state.value === 'true' ? '' : t('settings.unknown')
})

/** The day the list in use was published, in the window's language; '' until ya-line has said. */
const published = computed(() => {
  const when = list.state.published ? new Date(list.state.published) : null
  if (!when || Number.isNaN(when.getTime())) return ''
  return new Intl.DateTimeFormat(locale.value, { dateStyle: 'long', timeZone: 'UTC' }).format(when)
})

/** What the last Check now came to, in words; '' when there is nothing to say. */
const outcome = computed(() => {
  const key = `settings.general.compatibilityOutcome.${list.state.outcome ?? ''}`
  return list.state.outcome && te(key) ? t(key) : ''
})
const failure = computed(() => (list.state.failure ? failureText(list.state.failure, t, te) : ''))

async function toggle(on: boolean | null): Promise<void> {
  await setting.change(on ? 'true' : 'false')
}

onMounted(() => {
  void setting.load()
  void list.load()
})
</script>

<template>
  <div data-testid="compatibility">
    <v-tooltip :text="busy" :disabled="!busy" location="bottom">
      <template #activator="{ props: activator }">
        <div v-bind="activator" data-testid="setting-compatibility-area">
          <v-switch
            :label="t('settings.general.compatibility')"
            :model-value="setting.state.value === 'true'"
            :indeterminate="setting.state.value === undefined"
            :loading="setting.state.loading || setting.state.saving"
            :disabled="!!busy"
            :messages="messages"
            :error-messages="errors"
            color="primary"
            data-testid="setting-compatibility"
            @update:model-value="toggle"
          >
            <template #message="{ message }">
              <span class="text-body-small">{{ message }}</span>
            </template>
          </v-switch>
        </div>
      </template>
    </v-tooltip>
    <div class="d-flex align-center flex-wrap ga-3 mt-2">
      <span class="text-body-medium" data-testid="compatibility-published">
        <template v-if="published">
          {{ t('settings.general.compatibilityInUse', { date: published }) }}
        </template>
        <template v-else-if="list.state.loading">{{ t('settings.loading') }}</template>
        <template v-else>{{
          t('settings.general.compatibilityInUse', { date: t('settings.unknown') })
        }}</template>
      </span>
      <v-tooltip :text="checkWhy" :disabled="!checkWhy" location="bottom">
        <template #activator="{ props: activator }">
          <span v-bind="activator" data-testid="compatibility-check-area">
            <v-btn
              variant="tonal"
              color="primary"
              :loading="list.state.checking"
              :disabled="!!checkWhy"
              data-testid="compatibility-check"
              @click="list.check()"
            >
              {{
                list.state.checking
                  ? t('settings.general.compatibilityChecking')
                  : t('settings.general.compatibilityCheck')
              }}
            </v-btn>
          </span>
        </template>
      </v-tooltip>
    </div>
    <div v-if="outcome" class="text-body-small mt-2" data-testid="compatibility-outcome">
      {{ outcome }}
    </div>
    <v-alert
      v-if="failure"
      type="error"
      variant="tonal"
      density="compact"
      class="mt-2"
      data-testid="compatibility-error"
    >
      {{ failure }}
    </v-alert>
  </div>
</template>
