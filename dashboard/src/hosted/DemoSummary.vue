<script setup>
// The settings summary, where the embedded dashboard describes its server.
import { useUiStore } from '../stores/ui.js'

const ui = useUiStore()
const cell = 'flex min-w-0 flex-col gap-[7px] border-l border-line px-[18px] py-3.5 -ml-px'
const val = 'font-headline text-lead font-bold leading-[1.2] tracking-[-0.02em] tabular-nums text-fg-strong [overflow-wrap:anywhere]'
</script>

<template>
  <div class="grid grid-cols-[repeat(auto-fit,minmax(120px,1fr))] overflow-hidden rounded-xl border border-line bg-card">
    <div v-for="[label, value] in [['Status', 'Demo'], ['Version', ui.serverInfo?.version], ['Memories', ui.serverInfo?.memory_count], ['Storage', 'This page only'], ['Agent', 'None']]" :key="label" :class="cell">
      <div class="hm-label mb-0">{{ label }}</div>
      <div :class="val">{{ value }}</div>
    </div>
  </div>
</template>
