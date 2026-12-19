<script setup lang="ts">
import { computed, onMounted } from 'vue'
import { useI18n } from 'vue-i18n'
import type { Adapter } from '../adapter/types'
import { failureText } from '../composables/failureText'
import { createSetting, type Setting } from '../composables/setting'

/**
 * Resizing from the edges, in the General settings (ADR 0011): which sides of a window the
 * application draws its own frame for have a resize zone inside them while the shadow frames are
 * hidden, a check box each (`resize.top`, `resize.bottom`, `resize.left`, `resize.right`); a corner
 * has its zones when both its sides do. The top is off at first, as a drag from the top of a window
 * moves it.
 */
const props = defineProps<{ adapter: Adapter }>()
const { t, te } = useI18n()

const SIDES = ['top', 'bottom', 'left', 'right'] as const
type Side = (typeof SIDES)[number]
const settings = Object.fromEntries(
  SIDES.map((side) => [side, createSetting(props.adapter, `resize.${side}`)]),
) as Record<Side, Setting>

/** Why a side's check box cannot be used now, or '' when it can. */
function busy(side: Side): string {
  const state = settings[side].state
  if (state.loading) return t('settings.loading')
  if (state.saving) return t('settings.saving')
  return state.value === undefined ? t('settings.unknown') : ''
}

const restart = computed(() => SIDES.some((side) => settings[side].state.restart))
const errors = computed(() =>
  SIDES.flatMap((side) => {
    const failure = settings[side].state.failure
    return failure ? [failureText(failure, t, te)] : []
  }),
)

async function toggle(side: Side, on: boolean | null): Promise<void> {
  await settings[side].change(on ? 'true' : 'false')
}

onMounted(() => {
  for (const side of SIDES) void settings[side].load()
})
</script>

<template>
  <div data-testid="setting-resize">
    <div class="text-body-large">{{ t('settings.general.resize') }}</div>
    <div class="d-flex flex-wrap ga-4">
      <v-tooltip
        v-for="side in SIDES"
        :key="side"
        :text="busy(side)"
        :disabled="!busy(side)"
        location="bottom"
      >
        <template #activator="{ props: activator }">
          <div v-bind="activator" :data-testid="`setting-resize-${side}-area`">
            <v-checkbox
              :label="t(`settings.general.resizeSides.${side}`)"
              :model-value="settings[side].state.value === 'true'"
              :indeterminate="settings[side].state.value === undefined"
              :disabled="!!busy(side)"
              color="primary"
              density="compact"
              hide-details
              :data-testid="`setting-resize-${side}`"
              @update:model-value="(on: boolean | null) => toggle(side, on)"
            />
          </div>
        </template>
      </v-tooltip>
    </div>
    <div class="text-body-small text-medium-emphasis" data-testid="setting-resize-hint">
      {{ t('settings.general.resizeHint') }}
    </div>
    <div v-if="restart" class="text-body-small mt-1" data-testid="setting-resize-restart">
      {{ t('settings.restart') }}
    </div>
    <div
      v-for="(error, i) in errors"
      :key="i"
      class="text-body-small text-error mt-1"
      data-testid="setting-resize-error"
    >
      {{ error }}
    </div>
  </div>
</template>
