<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import type { Adapter } from '../adapter/types'
import StartOnLogin from '../settings/sections/StartOnLogin.vue'

/**
 * Menu and login: that ya-line adds the application to the application menu (`docs/desktop.md`),
 * and the start-on-login switch with its sentence, which says how to show the application where the
 * status finds no tray. /
 */
defineProps<{ adapter: Adapter; status: Record<string, string> }>()
const { t } = useI18n()
</script>

<template>
  <div data-testid="guide-login">
    <p class="text-body-medium mb-4" data-testid="guide-menu">{{ t('guide.login.menu') }}</p>
    <StartOnLogin :adapter="adapter" :status="status" />
  </div>
</template>
