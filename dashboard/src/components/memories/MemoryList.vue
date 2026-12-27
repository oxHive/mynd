<script setup>
import { computed, nextTick, onMounted, ref, watch } from 'vue'
import { useMemoriesStore } from '../../stores/memories.js'
import { useUiStore } from '../../stores/ui.js'
import { groupMemories } from '../../lib/listGroups.js'
import MemoryCard from './MemoryCard.vue'
import SkeletonCard from '../shared/SkeletonCard.vue'

const memories = useMemoriesStore()
const ui = useUiStore()
const root = ref(null)
const groupSelect = ref(null)

const groups = computed(() => groupMemories(memories.filtered, ui.listGroupBy, Date.now() / 1000))
const collapseKey = group => `${ui.listGroupBy}:${group.key}`
const isOpen = group => ui.listGroupBy === 'none' || !ui.listCollapsed.has(collapseKey(group))

function toggle(group) {
  if (isOpen(group)) ui.listCollapsed.add(collapseKey(group))
  else ui.listCollapsed.delete(collapseKey(group))
}

// Opens the group a memory is in. True if it was collapsed.
function reveal(id) {
  const group = groups.value.find(g => g.items.some(m => m.id === id))
  return !!group && ui.listCollapsed.delete(collapseKey(group))
}

// The button goes away with the filters, so focus moves to what stays.
function clearFilters() {
  memories.clearFilters()
  groupSelect.value.focus()
}

async function showSelected() {
  const id = memories.selected?.id
  if (!id) return
  reveal(id)
  await nextTick()
  root.value?.querySelector(`[data-memory-id="${id}"]`)?.scrollIntoView?.({ block: 'nearest' })
}

// The id, not the memory: a background refresh replaces the object and must not scroll.
watch([() => memories.selected?.id, () => ui.listGroupBy], showSelected)

// Instead of the open memory: the group the user asked for.
async function showTarget() {
  const group = groups.value.findIndex(g => g.key === ui.listTarget)
  ui.listTarget = null
  if (group < 0) return
  ui.listCollapsed.delete(collapseKey(groups.value[group]))
  await nextTick()
  const toggle = root.value?.querySelectorAll('.cgroup__toggle')[group]
  toggle?.scrollIntoView?.({ block: 'start' })
  toggle?.focus({ preventScroll: true })
}
onMounted(() => (ui.listTarget === null ? showSelected() : showTarget()))

// A refresh can move or remove what has focus. Runs before the page updates, to know what that was.
watch(groups, async () => {
  const at = document.activeElement
  if (!root.value?.contains(at)) return
  await nextTick()
  if (document.activeElement !== document.body) return
  const { memoryId } = at.dataset
  const next = at.isConnected ? at : memoryId && root.value?.querySelector(`[data-memory-id="${memoryId}"]`)
  if (next) next.focus({ preventScroll: true })
  if (document.activeElement === document.body) groupSelect.value?.focus({ preventScroll: true }) // gone, or in a collapsed group
})

defineExpose({ reveal })
</script>

<template>
  <div ref="root" class="p-4">
    <label class="mb-2 flex items-center justify-end gap-2 text-caption text-fg-muted">
      Group by
      <select ref="groupSelect" v-model="ui.listGroupBy" aria-label="Group by" class="hm-input" style="width:auto">
        <option value="project">Project</option>
        <option value="layer">Layer</option>
        <option value="updated">Last updated</option>
        <option value="none">No grouping</option>
      </select>
    </label>

    <div v-if="memories.loading" class="clist">
      <SkeletonCard v-for="i in 5" :key="i" />
    </div>
    <div v-else-if="!memories.filtered.length" class="p-6 text-center text-caption text-fg-muted">
      <template v-if="memories.all.length">
        <p class="mb-3">No memories match your filter.</p>
        <button type="button" class="hm-btn hm-btn-sm hm-btn-default" @click="clearFilters">Clear filters</button>
      </template>
      <p v-else>No memories yet. Ask Claude to remember something.</p>
    </div>
    <template v-else>
      <div v-for="(group, i) in groups" :key="collapseKey(group)" :class="{ 'mb-4.5': group.label }">
        <h2 v-if="group.label" class="mb-1.5">
          <button type="button" class="cgroup__toggle" :aria-expanded="isOpen(group)" :aria-controls="`clist-${i}`" @click="toggle(group)">
            <span class="material-symbols-outlined cgroup__arrow text-[18px]!" aria-hidden="true">expand_more</span>
            <span>{{ group.label }}</span>
            <span class="text-caption font-normal text-fg-muted">{{ group.items.length }}</span>
          </button>
        </h2>
        <ul v-show="isOpen(group)" :id="`clist-${i}`" class="clist">
          <li v-for="mem in group.items" :key="mem.id" class="grid grid-cols-1">
            <MemoryCard :mem="mem" :selected="memories.selected?.id === mem.id" @select="memories.select($event)" />
          </li>
        </ul>
      </div>
    </template>
  </div>
</template>

<style scoped>
.clist {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
  gap: 10px;
}

.cgroup__toggle {
  display: flex;
  width: 100%;
  align-items: center;
  gap: 8px;
  padding: 6px 4px;
  border-radius: 4px;
  cursor: pointer;
  text-align: left;
  font-family: var(--font-headline);
  font-size: var(--fs-ui);
  font-weight: 700;
  color: var(--fg-strong);
  overflow-wrap: anywhere;
}

.cgroup__toggle[aria-expanded="false"] .cgroup__arrow { transform: rotate(-90deg); }
</style>
