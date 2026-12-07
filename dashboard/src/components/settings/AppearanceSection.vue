<script setup>
import { computed, ref, watch } from 'vue'
import { useThemeStore } from '../../stores/theme.js'
import { useFontScaleStore, MIN_PX, MAX_PX, DEFAULT_PX } from '../../stores/fontScale.js'
import SegmentedControl from '../shared/SegmentedControl.vue'
import FilterChip from '../shared/FilterChip.vue'
import SettingRow from './SettingRow.vue'

const theme = useThemeStore()
const fontScale = useFontScaleStore()

const mode = computed({ get: () => theme.mode, set: v => theme.setMode(v) })

const THEME_OPTIONS = [
  { value: 'system', label: 'System', icon: 'computer' },
  { value: 'light', label: 'Light', icon: 'light_mode' },
  { value: 'dark', label: 'Dark', icon: 'dark_mode' },
]

const PRESETS = [[13, 'Small'], [14, 'Default'], [16, 'Large'], [18, 'Larger']]
const INFO = 'The size of body text. Everything else scales with it. Set the same number on another device to get the same size.'

// What the field shows while typing; the store only changes on commit.
const draft = ref(String(fontScale.px))
watch(() => fontScale.px, v => { draft.value = String(v) })

function commit() {
  const n = parseFloat(draft.value)
  if (Number.isFinite(n)) fontScale.setPx(n)
  // Always resync: a clamped value equal to the current one doesn't fire the watcher.
  draft.value = String(fontScale.px)
}
</script>

<template>
  <div class="rounded-xl border border-line bg-card px-[18px] py-1">
    <SettingRow label="Theme"><SegmentedControl v-model="mode" :options="THEME_OPTIONS" label="Theme" /></SettingRow>
    <hr class="m-0 h-px border-0 bg-line" />
    <SettingRow label="Base font size" :hint="'Default ' + DEFAULT_PX + ' px'" :info="INFO">
      <div class="flex flex-wrap items-center gap-x-3.5 gap-y-2.5">
        <div class="inline-flex h-[34px] items-stretch overflow-hidden rounded-md border border-field-line bg-field" role="group" aria-label="Base font size">
          <button
            type="button"
            class="inline-flex w-[34px] items-center justify-center text-fg-muted focus-visible:-outline-offset-2 enabled:hover:bg-chip enabled:hover:text-fg-strong disabled:text-fg-faint disabled:opacity-50"
            aria-label="Smaller, 1 px"
            :disabled="fontScale.px <= MIN_PX"
            @click="fontScale.setPx(fontScale.px - 1)"
          >
            <span class="material-symbols-outlined text-[18px]!" aria-hidden="true">remove</span>
          </button>
          <label class="inline-flex cursor-text items-center gap-[3px] border-x border-line px-2.5 focus-within:shadow-[inset_0_0_0_2px_var(--accent)]">
            <input
              :value="draft"
              type="number"
              inputmode="numeric"
              :min="MIN_PX"
              :max="MAX_PX"
              step="1"
              :aria-label="`Base font size in pixels, ${MIN_PX} to ${MAX_PX}`"
              class="w-[2.4em] bg-transparent p-0 text-right font-mono text-sm font-semibold text-fg-strong outline-none [appearance:textfield] [&::-webkit-inner-spin-button]:appearance-none [&::-webkit-outer-spin-button]:appearance-none"
              @input="draft = $event.target.value"
              @keydown.enter.prevent="commit"
              @blur="commit"
            />
            <span class="text-xs text-fg-muted" aria-hidden="true">px</span>
          </label>
          <button
            type="button"
            class="inline-flex w-[34px] items-center justify-center text-fg-muted focus-visible:-outline-offset-2 enabled:hover:bg-chip enabled:hover:text-fg-strong disabled:text-fg-faint disabled:opacity-50"
            aria-label="Larger, 1 px"
            :disabled="fontScale.px >= MAX_PX"
            @click="fontScale.setPx(fontScale.px + 1)"
          >
            <span class="material-symbols-outlined text-[18px]!" aria-hidden="true">add</span>
          </button>
        </div>
        <div class="flex flex-wrap gap-1.5" role="group" aria-label="Presets">
          <FilterChip
            v-for="[n, name] in PRESETS"
            :key="n"
            :label="`${name} ${n}`"
            :active="fontScale.px === n"
            @select="fontScale.setPx(n)"
          />
        </div>
      </div>
    </SettingRow>
  </div>
</template>
