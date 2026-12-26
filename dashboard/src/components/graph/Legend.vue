<script setup>
import { useUiStore } from '../../stores/ui.js'

const ui = useUiStore()
</script>

<template>
  <div class="flex flex-wrap items-center gap-x-5 gap-y-1.5 px-4 py-2 shrink-0 font-mono"
    style="min-height:40px; border-top:0.5px solid var(--hm-border-subtle); font-size:var(--fs-micro); color:var(--hm-text-tertiary)">
    <span class="flex items-center gap-1.5">
      <span class="hm-hex" style="width:10px; height:11px; background:var(--hm-personal)"></span>personal
    </span>
    <span class="flex items-center gap-1.5">
      <span class="hm-hex" style="width:10px; height:11px; background:var(--hm-workspace)"></span>workspace
    </span>
    <span v-if="ui.orgInfo?.configured" class="flex items-center gap-1.5">
      <span class="hm-hex" style="width:10px; height:11px; background:var(--hm-org)"></span>org
    </span>
    <span class="flex items-center gap-1.5">
      <span class="inline-block w-5 h-0 border-t-2 border-dashed" style="border-color:var(--hm-warning)"></span>pending
    </span>
    <span class="flex items-center gap-1.5">
      <span class="inline-block w-5 h-0 border-t-2" style="border-color:#ff7a45"></span>
      parent<span class="material-symbols-outlined text-[13px]!" style="color:#ff7a45" aria-hidden="true">arrow_forward</span>child
    </span>
    <span class="flex items-center gap-1.5">
      <span class="inline-block w-5 h-0 border-t-2" style="border-color:#c084fc"></span>sibling
    </span>
  </div>
</template>
