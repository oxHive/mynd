<script setup>
import { computed } from 'vue'
const props = defineProps({ label: String, value: String, active: Boolean, layer: String })
defineEmits(['select'])

// The design's chip (MYND-004): active chips are solid fills. Whole class
// names, so Tailwind's scanner sees them.
const LAYER_CLASS = {
  personal: 'border-personal bg-personal text-on-fill',
  workspace: 'border-workspace bg-workspace text-on-fill',
  org: 'border-org bg-org text-on-fill',
}
// Forced colors paint every chip alike; system colors keep the active one apart.
const FORCED_ACTIVE = 'forced-colors:border-[color:Highlight] forced-colors:bg-[color:Highlight] forced-colors:text-[color:HighlightText]'
const chipClass = computed(() => {
  if (!props.active) return 'border-line-strong bg-panel text-fg-muted hover:border-fg-faint hover:text-fg'
  return `${LAYER_CLASS[props.layer] ?? 'border-fg-strong bg-fg-strong text-white dark:border-accent dark:bg-accent dark:text-accent-fg'} ${FORCED_ACTIVE}`
})
</script>

<template>
  <button type="button" @click="$emit('select', value)" class="hm-btn hm-btn-sm" :class="chipClass" :aria-pressed="active">
    {{ label }}
  </button>
</template>
