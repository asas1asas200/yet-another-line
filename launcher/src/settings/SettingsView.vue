<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { useDisplay } from 'vuetify'
import { useI18n } from 'vue-i18n'
import type { Adapter } from '../adapter/types'
import RestartNotice from '../components/RestartNotice.vue'
import type { Activity, FlowState } from '../composables/flow'
import { resetFor } from '../composables/reset'
import { anyAwaitsRestart } from '../composables/setting'
import EmptyTab from './EmptyTab.vue'
import { CONTENT, TABS, type TabId } from './tabs'

/**
 * The settings: a view of the window in place of the main view, which the app bar's back button,
 * or Escape, leaves. One tab per area in a column at the left, each tab's content its own
 * component (`tabs.ts`), given the adapter and the status ya-line reports now. The view fills the
 * window and follows its size; a tab's content scrolls inside it. In a window narrower than
 * `NARROW` the tabs show their icons alone, each with its name as its label and as a tooltip.
 * While settings changed as the application ran wait for its restart, the restart notice shows
 * above every tab's content. After a Wipe every tab is made anew, as when the settings open, so that
 * it shows what ya-line reports now.
 */
const props = defineProps<{
  adapter: Adapter
  status?: Record<string, string>
  flow: FlowState
}>()
const emit = defineEmits<{ run: [activity: Activity]; close: [] }>()
const tab = ref<TabId>('general')
const { t } = useI18n()

/** The width under which the tabs show their icons alone, in pixels. */
const NARROW = 600
const { width } = useDisplay()
const narrow = computed(() => width.value < NARROW)

const reset = resetFor(props.adapter)
/** Why the restart waits: a reset of the Maintenance tab runs; '' when none does. */
const held = computed(() => (reset.state.running ? t('action.why.reset') : ''))
const restartShown = computed(() => props.status?.state === 'running' && anyAwaitsRestart())

/**
 * Escape leaves the settings, unless an overlay over them takes it first, such as the Wipe
 * confirmation or a list that is open: heard before the overlay hears it, while it is still open.
 */
function onKeydown(event: KeyboardEvent): void {
  if (event.key !== 'Escape' || event.defaultPrevented) return
  if (document.querySelector('.v-overlay--active:not(.v-tooltip)')) return
  emit('close')
}
onMounted(() => window.addEventListener('keydown', onKeydown, true))
onBeforeUnmount(() => window.removeEventListener('keydown', onKeydown, true))
</script>

<template>
  <!-- The view takes what the window leaves under the app bar, and no more: the tabs and the tab's
       content scroll inside it, so that it follows the window's size. -->
  <div
    class="d-flex"
    style="height: calc(100dvh - var(--v-layout-top, 0px) - var(--v-layout-bottom, 0px))"
    data-testid="settings"
    :data-narrow="narrow ? 'yes' : 'no'"
  >
    <v-tabs
      v-model="tab"
      direction="vertical"
      color="primary"
      class="flex-shrink-0 overflow-y-auto"
    >
      <v-tooltip
        v-for="item in TABS"
        :key="item.id"
        :text="t(`settings.tabs.${item.id}`)"
        :disabled="!narrow"
        location="end"
      >
        <template #activator="{ props: tooltip }">
          <v-tab
            v-bind="tooltip"
            :value="item.id"
            :prepend-icon="narrow ? undefined : item.icon"
            :aria-label="narrow ? t(`settings.tabs.${item.id}`) : undefined"
            :min-width="narrow ? 0 : undefined"
            :data-testid="`tab-${item.id}`"
          >
            <v-icon v-if="narrow" :icon="item.icon" />
            <template v-else>{{ t(`settings.tabs.${item.id}`) }}</template>
          </v-tab>
        </template>
      </v-tooltip>
    </v-tabs>
    <v-divider vertical />
    <div class="flex-grow-1 overflow-y-auto" data-testid="settings-body">
      <div style="max-width: 720px">
        <RestartNotice
          v-if="restartShown"
          class="mx-6 mt-6"
          :flow="flow"
          :held="held"
          @run="(activity) => emit('run', activity)"
        />
        <v-window :key="reset.state.wipes" v-model="tab">
          <v-window-item
            v-for="item in TABS"
            :key="item.id"
            :value="item.id"
            :transition="false"
            :reverse-transition="false"
            :data-testid="`panel-${item.id}`"
          >
            <component
              :is="CONTENT[item.id]"
              v-if="CONTENT[item.id]"
              :adapter="adapter"
              :status="status"
            />
            <EmptyTab v-else />
          </v-window-item>
        </v-window>
      </div>
    </div>
  </div>
</template>
