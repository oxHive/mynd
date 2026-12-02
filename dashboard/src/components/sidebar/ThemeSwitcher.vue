<script setup>
import { useThemeStore } from '../../stores/theme.js'

const theme = useThemeStore()

const OPTIONS = [
  { value: 'system', label: 'System theme', icon: 'computer' },
  { value: 'light', label: 'Light theme', icon: 'light_mode' },
  { value: 'dark', label: 'Dark theme', icon: 'dark_mode' },
]
</script>

<template>
  <!-- MYND-005: same setting as Settings > Appearance > Theme. The sidebar is always dark, so side-* colors in both themes. -->
  <div role="radiogroup" aria-label="Theme" class="mt-2.5 flex gap-0.5 rounded-[4px] border border-side-border bg-side p-0.5">
    <button
      v-for="o in OPTIONS"
      :key="o.value"
      type="button"
      role="radio"
      :aria-checked="theme.mode === o.value"
      :aria-label="o.label"
      :title="o.label"
      class="relative flex h-[26px] flex-1 items-center justify-center rounded-[3px] border [transition:background-color_.15s,color_.15s,border-color_.15s,scale_.18s_cubic-bezier(.34,1.56,.64,1)] hover:z-[1] hover:bg-side-active hover:text-white focus-visible:z-[1] focus-visible:bg-side-active focus-visible:text-white focus-visible:outline-primary-dark focus-visible:outline-offset-1 motion-safe:hover:scale-110 motion-safe:focus-visible:scale-110 motion-safe:active:scale-[1.04]"
      :class="theme.mode === o.value ? 'border-side-border-strong bg-side-active text-white' : 'border-transparent text-side-muted'"
      @click="theme.setMode(o.value)"
    >
      <span class="material-symbols-outlined text-[16px]!" aria-hidden="true">{{ o.icon }}</span>
    </button>
  </div>
</template>
