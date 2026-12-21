<script setup>
import { computed, watch } from 'vue'
import { useGraphStore } from '../../stores/graph.js'
import { useMemoriesStore } from '../../stores/memories.js'
import { useAuditStore } from '../../stores/audit.js'
import { useUiStore } from '../../stores/ui.js'
import TagFilter from '../shared/TagFilter.vue'

const graph = useGraphStore()
const memories = useMemoriesStore()
const audit = useAuditStore()
const ui = useUiStore()

const ALL_LAYER_FILTERS = [
  { label: 'All', value: 'all' },
  { label: 'Personal', value: 'personal' },
  { label: 'Workspace', value: 'workspace' },
  { label: 'Org', value: 'org' },
]

// Org filter only makes sense when the server actually has [org_sync]
// configured — otherwise it's a picker for a layer nothing can ever be in.
const LAYER_FILTERS = computed(() =>
  ui.orgInfo?.configured ? ALL_LAYER_FILTERS : ALL_LAYER_FILTERS.filter(f => f.value !== 'org')
)
// Leaving org mode with the Org filter selected resets it to All (MYND-014).
watch(LAYER_FILTERS, fs => {
  if (!fs.some(f => f.value === graph.layerFilter)) graph.layerFilter = 'all'
}, { immediate: true })

function jumpToMatch() {
  const q = graph.searchQuery.trim().toLowerCase()
  if (!q) return
  // The canvas's own match test (GraphCanvas), so Enter never picks a node the filters dim.
  const match = memories.all.find(m => m.title.toLowerCase().includes(q) &&
    (graph.layerFilter === 'all' || m.layer === graph.layerFilter) && graph.matchesTagFilter(m.tags))
  if (match) graph.selectedNodeId = match.id
}

function resetZoom() {
  graph.zoom = 2
}
</script>

<template>
  <div class="flex items-center gap-3 px-4 shrink-0"
    style="height:52px; border-bottom:0.5px solid var(--hm-border-subtle); background:var(--hm-bg-surface)">

    <div class="relative w-[220px] shrink-0">
      <span class="material-symbols-outlined text-[15px]! pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2" aria-hidden="true"
        style="color:var(--hm-text-tertiary)">search</span>
      <input class="hm-input pl-7" placeholder="Find node…" aria-label="Find a memory in the graph" v-model="graph.searchQuery" @keyup.enter="jumpToMatch" />
    </div>

    <div class="layer-switch" role="group" aria-label="Filter by layer">
      <button v-for="f in LAYER_FILTERS" :key="f.value" type="button" class="layer-switch__item"
        :class="{ 'layer-switch__item--active': graph.layerFilter === f.value }"
        :aria-pressed="graph.layerFilter === f.value"
        @click="graph.layerFilter = f.value">
        {{ f.label }}
      </button>
    </div>

    <TagFilter v-model="graph.tagFilter" />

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
.layer-switch {
  display: flex;
  align-items: center;
  gap: 2px;
  padding: 2px;
  border-radius: 7px;
  background: var(--hm-bg-elevated);
  border: 0.5px solid var(--hm-border-subtle);
}

.layer-switch__item {
  border: none;
  background: transparent;
  padding: 5px 11px;
  border-radius: 5px;
  font-size: var(--fs-micro);
  color: var(--hm-text-tertiary);
  cursor: pointer;
  transition: background 0.1s, color 0.1s;
}

.layer-switch__item:hover {
  color: var(--hm-text-secondary);
}

.layer-switch__item--active {
  background: var(--hm-bg-overlay);
  color: var(--hm-text-primary);
  font-weight: 500;
  box-shadow: 0 1px 2px rgba(0, 0, 0, 0.25);
}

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
