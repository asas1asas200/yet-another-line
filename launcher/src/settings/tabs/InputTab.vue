<script setup lang="ts">
import type { Adapter } from '../../adapter/types'
import InputSettings from '../sections/InputSettings.vue'

/**
 * Input: the input method the desktop runs, as ya-line found it, and the input method and the input
 * style Wine is set up for, each of which can be named instead of left to ya-line. A change reaches
 * a running application when it restarts. The guide's Typing page shows the same section. /
 */
// `status` is the dialog's for every tab; Input does not read it.
defineProps<{ adapter: Adapter; status?: Record<string, string> }>()
</script>

<template>
  <div class="pa-6">
    <InputSettings :adapter="adapter" />
  </div>
</template>
