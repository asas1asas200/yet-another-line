<script setup lang="ts">
import { computed, onMounted, reactive } from 'vue'
import { useI18n } from 'vue-i18n'
import { mdiOpenInNew } from '@mdi/js'
import type { Adapter } from '../../adapter/types'
import { get, type YaLineError } from '../../adapter/records'
import ErrorAlert from '../../components/ErrorAlert.vue'
import { noticeFor } from '../../composables/notice'
import { runCommand } from '../../composables/ya-line'
import { selectedRuntime } from '../../format/runtime'

/**
 * About: the first-run notice's statement, with the terms of use; ya-line's version, the selected
 * Runtime with its version, and the application's version; ya-line's licence; and the components
 * the AppImage carries, each with its version and licence, as `ya-line about` reports them from the
 * list the AppImage's build made (`docs/appimage.md`). /
 */
const props = defineProps<{ adapter: Adapter; status?: Record<string, string> }>()
const { t, locale } = useI18n()
const notice = noticeFor(props.adapter)
const status = computed(() => props.status ?? {})

/** The groups of the list, in its order. */
const GROUPS = ['ya-line', 'window', 'frontend', 'library', 'image', 'runtime'] as const

interface Component {
  group: string
  name: string
  version: string
  licence: string
  /** Where the source of its build is, when the list says. */
  source: string
}

const about = reactive({
  /** True until `ya-line about` has ended. */
  loading: true,
  /** Whether it failed, and what it reported then. */
  failed: false,
  failure: null as YaLineError | null,
  version: '',
  licence: '',
  /** How many components the list names, `none` without a list, `unreadable` with a bad one. */
  components: '',
  reason: '',
  texts: '',
  list: [] as Component[],
  /**
   * The credits the fonts ya-line offers ask for: a font's name with what its licence asks to say.
   */
  attributions: [] as { name: string; text: string }[],
  licenceText: [] as string[],
})

onMounted(async () => {
  try {
    const result = await runCommand(
      props.adapter,
      ['about'],
      (record) => {
        if (record.kind === 'about') {
          about.version = get(record, 'version') ?? ''
          about.licence = get(record, 'licence') ?? ''
          about.components = get(record, 'components') ?? ''
          about.reason = get(record, 'reason') ?? ''
          about.texts = get(record, 'texts') ?? ''
        } else if (record.kind === 'attribution') {
          about.attributions.push({
            name: get(record, 'name') ?? '',
            text: get(record, 'text') ?? '',
          })
        } else if (record.kind === 'component') {
          about.list.push({
            group: get(record, 'group') ?? '',
            name: get(record, 'name') ?? '',
            version: get(record, 'version') ?? '',
            licence: get(record, 'licence') ?? '',
            source: get(record, 'source') ?? '',
          })
        }
      },
      (text) => about.licenceText.push(text),
    )
    about.failed = result.exitCode !== 0 || !about.version
    about.failure = result.error
  } catch {
    about.failed = true
  } finally {
    about.loading = false
  }
})

/**
 * A value `ya-line about` gives, or that it is still being asked, or unknown when it did not say.
 */
function told(value: string): string {
  if (about.loading) return t('settings.about.loading')
  return value || t('settings.unknown')
}

/** The selected Runtime, by its identifier as well when it is one of ya-line's own. */
const runtime = computed(() => {
  const words = selectedRuntime(t, status.value)
  const id = status.value['runtime.id']
  if (status.value['runtime.source'] === 'managed' && id)
    return t('settings.about.runtimeWithId', { runtime: words, id })
  return words
})

/** The application's version, as the status says it. */
const application = computed(() => {
  const version = status.value['application.version']
  if (version) return version
  if (status.value.installed === 'no') return t('status.summary.notInstalled')
  return t('settings.unknown')
})

/** What the list is, in words: being read, none, unreadable, or how many it names and where. */
const listText = computed(() => {
  if (about.loading) return t('settings.about.loading')
  if (about.components === 'none') return t('settings.about.none')
  if (about.components === 'unreadable')
    return t('settings.about.unreadable', { reason: about.reason })
  // A count ya-line gave, matching what it listed; anything else is not known.
  if (about.failed || about.components !== String(about.list.length)) return t('settings.unknown')
  return t('settings.about.listed', { count: about.list.length, texts: about.texts })
})

/** The components, by group, in the list's order. */
const groups = computed(() =>
  GROUPS.map((id) => ({ id, items: about.list.filter((c) => c.group === id) })).filter(
    (group) => group.items.length > 0,
  ),
)
</script>

<template>
  <div class="pa-6" data-testid="about">
    <div class="text-title-small">{{ t('app.name') }}</div>
    <p class="text-body-medium mt-1" data-testid="about-statement">{{ t('notice.text') }}</p>
    <v-btn
      variant="text"
      class="mt-2"
      :append-icon="mdiOpenInNew"
      data-testid="about-terms"
      @click="notice.openTerms(locale)"
    >
      {{ t('notice.terms') }}
    </v-btn>
    <ErrorAlert
      v-if="notice.state.openFailure"
      class="mt-3"
      :error="notice.state.openFailure"
      testid="about-terms-failed"
    />

    <v-divider class="my-6" />
    <ErrorAlert
      v-if="about.failed && about.failure"
      class="mb-4"
      :error="about.failure"
      testid="about-failed"
    />
    <v-alert
      v-else-if="about.failed"
      class="mb-4"
      type="error"
      variant="tonal"
      data-testid="about-failed"
    >
      {{ t('settings.about.failed') }}
    </v-alert>
    <v-table density="compact" data-testid="about-versions">
      <tbody>
        <tr>
          <td>{{ t('settings.about.ya-line') }}</td>
          <td data-testid="about-ya-line">{{ told(about.version) }}</td>
        </tr>
        <tr>
          <td>{{ t('settings.about.runtime') }}</td>
          <td data-testid="about-runtime">{{ runtime }}</td>
        </tr>
        <tr>
          <td>{{ t('settings.about.application') }}</td>
          <td data-testid="about-application">{{ application }}</td>
        </tr>
        <tr>
          <td>{{ t('settings.about.licence') }}</td>
          <td data-testid="about-licence">{{ told(about.licence) }}</td>
        </tr>
      </tbody>
    </v-table>
    <v-expansion-panels v-if="about.licenceText.length" class="mt-3" variant="accordion">
      <v-expansion-panel data-testid="about-licence-panel">
        <v-expansion-panel-title>{{ t('settings.about.licenceText') }}</v-expansion-panel-title>
        <v-expansion-panel-text>
          <pre
            class="text-body-small"
            style="white-space: pre-wrap"
            data-testid="about-licence-text"
            >{{ about.licenceText.join('\n') }}</pre
          >
        </v-expansion-panel-text>
      </v-expansion-panel>
    </v-expansion-panels>

    <v-divider class="my-6" />
    <div class="text-title-small">{{ t('settings.about.components') }}</div>
    <p class="text-body-medium mt-1" data-testid="about-components-text">{{ listText }}</p>
    <v-expansion-panels v-if="groups.length" class="mt-3" variant="accordion">
      <v-expansion-panel
        v-for="group in groups"
        :key="group.id"
        :data-testid="`about-group-${group.id}`"
      >
        <v-expansion-panel-title>
          {{ t(`settings.about.groups.${group.id}`, { count: group.items.length }) }}
        </v-expansion-panel-title>
        <v-expansion-panel-text>
          <v-table density="compact">
            <thead>
              <tr>
                <th>{{ t('settings.about.name') }}</th>
                <th>{{ t('settings.about.version') }}</th>
                <th>{{ t('settings.about.licence') }}</th>
              </tr>
            </thead>
            <tbody>
              <tr
                v-for="component in group.items"
                :key="`${component.name}@${component.version}`"
                data-testid="about-component"
              >
                <td>{{ component.name }}</td>
                <td>{{ component.version }}</td>
                <td>
                  {{ component.licence }}
                  <div
                    v-if="component.source"
                    class="text-body-small"
                    data-testid="about-component-source"
                  >
                    {{ t('settings.about.source', { source: component.source }) }}
                  </div>
                </td>
              </tr>
            </tbody>
          </v-table>
        </v-expansion-panel-text>
      </v-expansion-panel>
    </v-expansion-panels>

    <template v-if="about.attributions.length">
      <v-divider class="my-6" />
      <div class="text-title-small">{{ t('settings.about.fonts') }}</div>
      <p
        v-for="credit in about.attributions"
        :key="credit.name"
        class="text-body-medium mt-1"
        data-testid="about-attribution"
      >
        {{ credit.text }}
      </p>
    </template>
  </div>
</template>
