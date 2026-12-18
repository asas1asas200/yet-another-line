<script setup lang="ts">
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { mdiClose } from '@mdi/js'
import type { Adapter } from '../adapter/types'
import EmptyTab from './EmptyTab.vue'
import { CONTENT, TABS, type TabId } from './tabs'

/**
 * The settings dialog: one tab per area, each tab's content its own component (`tabs.ts`), given
 * the adapter and the status ya-line reports now. The body keeps one height whichever tab is shown;
 * a tab longer than it scrolls inside. /
 */
defineProps<{ adapter: Adapter; status?: Record<string, string> }>()
const open = defineModel<boolean>({ default: false })
const tab = ref<TabId>('general')
const { t } = useI18n()
</script>

<template>
  <v-dialog v-model="open" max-width="760">
    <v-card border data-testid="settings">
      <v-card-title class="d-flex align-center">
        <span>{{ t('settings.title') }}</span>
        <v-spacer />
        <v-btn
          icon
          variant="text"
          :aria-label="t('settings.close')"
          data-testid="settings-close"
          @click="open = false"
        >
          <v-icon :icon="mdiClose" />
        </v-btn>
      </v-card-title>
      <v-divider />
      <div class="d-flex" style="height: 480px" data-testid="settings-body">
        <v-tabs v-model="tab" direction="vertical" color="primary" class="flex-shrink-0">
          <v-tab
            v-for="item in TABS"
            :key="item.id"
            :value="item.id"
            :prepend-icon="item.icon"
            :data-testid="`tab-${item.id}`"
          >
            {{ t(`settings.tabs.${item.id}`) }}
          </v-tab>
        </v-tabs>
        <v-divider vertical />
        <v-window v-model="tab" class="flex-grow-1 overflow-y-auto">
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
    </v-card>
  </v-dialog>
</template>
