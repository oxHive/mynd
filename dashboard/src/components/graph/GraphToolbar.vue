<script setup>
import { useGraphStore } from '../../stores/graph.js'
import { useMemoriesStore } from '../../stores/memories.js'
import { useAuditStore } from '../../stores/audit.js'
import FilterMenu from '../memories/FilterMenu.vue'

const graph = useGraphStore()
const memories = useMemoriesStore()
const audit = useAuditStore()

function jumpToMatch() {
  const q = memories.searchQuery.trim().toLowerCase()
  if (!q) return
  const match = memories.filtered.find(m => m.title.toLowerCase().includes(q))
  if (match) memories.select(match)
}

function resetZoom() {
  graph.zoom = 2
}
</script>

<template>
  <div class="flex flex-wrap items-center gap-x-3 gap-y-2 px-4 py-2 shrink-0"
    style="min-height:52px; border-bottom:0.5px solid var(--hm-border-subtle); background:var(--hm-bg-surface)">

    <div class="relative w-[220px] shrink-0">
      <span class="material-symbols-outlined text-[15px]! pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2" aria-hidden="true"
        style="color:var(--hm-text-tertiary)">search</span>
      <input class="hm-input pl-7" placeholder="Find node…" aria-label="Find a memory in the graph" v-model="memories.searchQuery" @keyup.enter="jumpToMatch" />
    </div>

    <FilterMenu />

    <div class="flex items-center gap-2 ml-auto">
      <div class="zoom-group">
        <button class="zoom-group__btn" aria-label="Zoom out" @click="graph.zoom = Math.max(1, graph.zoom - 1)">
          <span class="material-symbols-outlined text-[14px]!" aria-hidden="true">remove</span>
        </button>
        <span class="zoom-group__label font-mono">L{{ graph.zoom }}</span>
        <button class="zoom-group__btn" aria-label="Reset zoom" @click="resetZoom">
          <span class="material-symbols-outlined text-[14px]!" aria-hidden="true">fit_screen</span>
        </button>
        <button class="zoom-group__btn" aria-label="Zoom in" @click="graph.zoom = Math.min(3, graph.zoom + 1)">
          <span class="material-symbols-outlined text-[14px]!" aria-hidden="true">add</span>
        </button>
      </div>
      <button class="hm-btn hm-btn-ghost hm-btn-sm" title="Re-layout graph" aria-label="Re-layout graph" @click="graph.requestRelayout()">
        <span class="material-symbols-outlined text-[15px]!" aria-hidden="true">refresh</span>
      </button>
      <button class="hm-btn hm-btn-sm audit-btn" @click="audit.openPanel()">
        <span class="material-symbols-outlined text-[15px]!" aria-hidden="true">auto_awesome</span>
        {{ audit.phase === 'auditing' ? 'auditing…' : 'audit' }}
      </button>
    </div>
  </div>
</template>

<style scoped>
.zoom-group {
  display: flex;
  align-items: center;
  gap: 1px;
  padding: 2px;
  border-radius: 7px;
  border: 0.5px solid var(--hm-border-subtle);
  background: var(--hm-bg-elevated);
}

.zoom-group__btn {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 24px;
  height: 24px;
  border: none;
  border-radius: 5px;
  background: transparent;
  color: var(--hm-text-secondary);
  cursor: pointer;
}

.zoom-group__btn:hover {
  background: var(--hm-bg-overlay);
  color: var(--hm-text-primary);
}

.zoom-group__label {
  font-size: var(--fs-micro);
  color: var(--hm-text-tertiary);
  padding: 0 4px;
  min-width: 22px;
  text-align: center;
}

.audit-btn {
  display: flex;
  align-items: center;
  gap: 6px;
  background: var(--hm-accent);
  border-color: var(--hm-accent);
  color: var(--hm-bg-base);
  font-weight: 600;
}

.audit-btn:hover {
  background: color-mix(in srgb, var(--hm-accent) 88%, white);
}
</style>
