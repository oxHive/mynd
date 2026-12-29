<script setup>
import { computed, nextTick, onMounted, onUnmounted, ref, useId, watch } from 'vue'
import { useMemoriesStore } from '../../stores/memories.js'
import { useTagSettingsStore } from '../../stores/tagSettings.js'
import { useUiStore } from '../../stores/ui.js'
import { projectOf } from '../../lib/filter.js'
import { useMenuEscape } from '../../lib/overlays.js'
import FilterChip from '../shared/FilterChip.vue'
import TagChip from '../shared/TagChip.vue'

const memories = useMemoriesStore()
const tagSettings = useTagSettingsStore()
const ui = useUiStore()
const id = useId()
const open = ref(false)
const tagQuery = ref('')
const root = ref(null)
const toggleBtn = ref(null)
const projectSelect = ref(null)
const tagSearch = ref(null)

function handleDocClick(e) {
  if (open.value && !root.value.contains(e.target)) open.value = false
}
// Capturing: the graph keeps a press on it to itself.
onMounted(() => document.addEventListener('mousedown', handleDocClick, true))
onUnmounted(() => document.removeEventListener('mousedown', handleDocClick, true))

const LAYERS = [
  { label: 'All', value: 'all' },
  { label: 'Personal', value: 'personal' },
  { label: 'Workspace', value: 'workspace' },
  { label: 'Org', value: 'org' },
]
// Without [org_sync] on the server, no memory can be in the org layer.
const layers = computed(() => (ui.orgInfo?.configured ? LAYERS : LAYERS.filter(l => l.value !== 'org')))
// Leaving org mode with the Org filter selected resets it to All (MYND-014).
watch(layers, ls => {
  if (!ls.some(l => l.value === memories.layerFilter)) memories.layerFilter = 'all'
}, { immediate: true })

const projects = computed(() => {
  const names = [...new Set([...memories.projects, memories.projectFilter].filter(Boolean))].sort()
  const count = name => memories.all.filter(m => (projectOf(m.tags) ?? '') === name).length
  return [
    { value: null, label: `All projects (${memories.all.length})` },
    ...names.map(name => ({ value: name, label: `${name} (${count(name)})` })),
    { value: '', label: `No project (${count('')})` },
  ]
})

// The tags in use, with an ns:* row above each namespace, plus any picked one no memory has now.
const tags = computed(() => {
  const counts = new Map(memories.tagFilters.map(t => [t, 0]))
  for (const m of memories.all) {
    const own = new Set()
    for (const raw of m.tags || []) {
      const tag = raw.toLowerCase()
      if (tag.startsWith('project:')) continue // chosen above
      own.add(tag)
      if (tag.includes(':')) own.add(`${tag.slice(0, tag.indexOf(':'))}:*`)
    }
    for (const tag of own) counts.set(tag, (counts.get(tag) ?? 0) + 1)
  }
  // Registered namespaces first, in their order, then the others; tags without one last.
  const order = Object.keys(tagSettings.namespaces)
  const rank = ns => (ns === null ? Infinity : order.includes(ns) ? order.indexOf(ns) : order.length)
  return [...counts]
    .map(([tag, count]) => ({ tag, count, any: tag.endsWith(':*'), ns: tag.includes(':') ? tag.slice(0, tag.indexOf(':')) : null }))
    .sort((a, b) => (a.ns === b.ns ? b.any - a.any || a.tag.localeCompare(b.tag)
      : rank(a.ns) === rank(b.ns) ? a.ns.localeCompare(b.ns) : rank(a.ns) - rank(b.ns)))
})
const listed = computed(() => {
  const q = tagQuery.value.trim().toLowerCase()
  return tags.value.filter(t => t.tag.includes(q))
})

const active = computed(() => {
  const { projectFilter, layerFilter, tagFilters, tagMatch } = memories
  const on = []
  if (projectFilter !== null) {
    on.push({ kind: 'project', value: projectFilter || 'No project', clear: () => { memories.projectFilter = null } })
  }
  if (layerFilter !== 'all') {
    const { label } = LAYERS.find(l => l.value === layerFilter)
    on.push({ kind: 'layer', value: label, clear: () => { memories.layerFilter = 'all' } })
  }
  // More than two show as a count, so the toolbar stays short.
  if (tagFilters.length > 2) {
    on.push({ kind: 'tag', value: `${tagMatch === 'all' ? 'All' : 'Any'} of ${tagFilters.length} tags`, clear: () => { memories.tagFilters = [] } })
  } else {
    on.push(...tagFilters.map(tag => ({
      kind: 'tag', value: tag, clear: () => { memories.tagFilters = tagFilters.filter(t => t !== tag) },
    })))
  }
  return on
})

// The cleared chip unmounts, so focus moves to the Filter button.
function clear(filter) {
  filter.clear()
  toggleBtn.value.focus()
}

function clearAll() {
  const { searchQuery } = memories
  memories.clearFilters()
  memories.searchQuery = searchQuery // it has its own field, outside this menu
  toggleBtn.value.focus()
}

function pickAllTags(e) {
  memories.tagFilters = []
  e.target.checked = true // also when it already was, and the click unchecked it
}

// Unticked, a tag no memory has now loses its row and the focus with it.
async function keepFocus(e) {
  await nextTick()
  if (!e.target.isConnected) tagSearch.value?.focus()
}

async function toggle() {
  open.value = !open.value
  if (!open.value) return
  tagQuery.value = ''
  await nextTick()
  projectSelect.value?.focus()
}

function close() {
  open.value = false
  toggleBtn.value.focus()
}
useMenuEscape(open, close)
</script>

<template>
  <div ref="root" class="filter flex min-w-0 flex-wrap items-center gap-[7px]">
    <button ref="toggleBtn" type="button" class="hm-btn hm-btn-sm hm-btn-default" :aria-expanded="open" :aria-controls="`${id}-menu`" @click="toggle">
      <span class="material-symbols-outlined text-[17px]!" aria-hidden="true">filter_list</span>Filter
    </button>
    <button
      v-for="f in active" :key="f.kind + f.value" type="button"
      class="inline-flex max-w-[170px] items-center gap-[5px] rounded-full bg-accent-tint py-[5px] pr-2 pl-[11px] text-caption font-semibold text-accent"
      :aria-label="`Clear ${f.kind} filter: ${f.value}`" :title="`Clear ${f.kind} filter: ${f.value}`" @click="clear(f)"
    >
      <span class="truncate">{{ f.value }}</span>
      <span class="material-symbols-outlined text-[14px]!" aria-hidden="true">close</span>
    </button>

    <div v-if="open" :id="`${id}-menu`" class="filter-menu" role="group" aria-label="Filters">
      <label class="hm-label" :for="`${id}-project`">Project</label>
      <select :id="`${id}-project`" ref="projectSelect" v-model="memories.projectFilter" class="hm-input shrink-0">
        <option v-for="p in projects" :key="p.label" :value="p.value">{{ p.label }}</option>
      </select>

      <div class="hm-label mt-3.5">Layer</div>
      <div class="flex flex-wrap gap-1.5" role="group" aria-label="Filter by layer">
        <FilterChip
          v-for="l in layers" :key="l.value" :label="l.label" :value="l.value" :layer="l.value"
          :active="memories.layerFilter === l.value" @select="memories.layerFilter = $event"
        />
      </div>

      <div :id="`${id}-tags`" class="hm-label mt-3.5">Tags</div>
      <input ref="tagSearch" v-model="tagQuery" class="hm-input shrink-0" placeholder="Search tags..." aria-label="Search tags" />
      <div class="mt-2 flex max-h-[190px] shrink-0 flex-col overflow-y-auto" role="group" :aria-labelledby="`${id}-tags`">
        <label v-if="!tagQuery.trim()" class="filter-menu__tag">
          <input type="checkbox" :id="`${id}-all-tags`" :checked="!memories.tagFilters.length" @change="pickAllTags" />All tags
        </label>
        <label v-for="t in listed" :key="t.tag" class="filter-menu__tag">
          <input v-model="memories.tagFilters" type="checkbox" :id="`${id}-tag-${t.tag}`" :value="t.tag" @change="keepFocus" />
          <TagChip :tag="t.tag" />
          <span v-if="t.any" class="text-micro text-fg-muted">any value</span>
          <span class="ml-auto pr-1.5 text-caption text-fg-muted">{{ t.count }}</span>
        </label>
        <p v-if="!listed.length" class="mx-1 my-0.5 text-caption text-fg-muted">No tags match.</p>
      </div>

      <div v-if="memories.tagFilters.length > 1" class="mt-3 flex items-center justify-between text-ui text-fg">
        Match
        <div class="flex gap-0.5 rounded-lg border border-line p-0.5" role="group" aria-label="Match">
          <button
            v-for="[value, label] in [['any', 'Any of them'], ['all', 'All of them']]" :key="value" type="button"
            class="rounded px-[9px] py-[3px] text-caption font-semibold"
            :class="memories.tagMatch === value ? 'bg-accent-tint text-accent forced-colors:bg-[color:Highlight] forced-colors:text-[color:HighlightText]' : 'text-fg-muted hover:bg-chip hover:text-fg'"
            :aria-pressed="memories.tagMatch === value" @click="memories.tagMatch = value"
          >{{ label }}</button>
        </div>
      </div>

      <div class="mt-[18px] flex justify-between">
        <button type="button" class="hm-btn hm-btn-sm hm-btn-ghost" :disabled="!active.length" @click="clearAll">Clear all</button>
        <button type="button" class="hm-btn hm-btn-sm hm-btn-primary" @click="close">Done</button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.filter { position: relative; }

.filter-menu {
  position: absolute;
  top: calc(100% + 8px);
  left: 0;
  z-index: 40;
  width: 300px;
  max-height: calc(70vh / var(--zoom, 1)); /* the base font size zooms vh too */
  overflow-y: auto;
  padding: 16px;
  display: flex;
  flex-direction: column;
  background: var(--card);
  border: 1px solid var(--line-strong);
  border-radius: var(--radius-md);
  box-shadow: var(--shadow-lg);
}

/* Too narrow to open under the button: it lines up with the right end of the toolbar. */
@container (max-width: 860px) {
  .filter { position: static; }
  .filter-menu { left: auto; right: 16px; }
}

.filter-menu__tag {
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 6px 4px;
  font-size: var(--fs-ui);
  color: var(--fg);
  border-radius: var(--radius-sm);
  cursor: pointer;
}

.filter-menu__tag:hover {
  background: var(--chip);
}

.filter-menu__tag input {
  accent-color: var(--accent);
}
</style>
