<script setup>
import { computed, ref, onMounted, onUnmounted } from 'vue'
import { useMemoriesStore } from '../../stores/memories.js'
import { useTagSettingsStore } from '../../stores/tagSettings.js'
import TagChip from './TagChip.vue'

// modelValue is a single filter string: '' (off), 'ns:*' (any value in
// namespace ns), 'ns:value' (exact namespace tag), or a bare tag with no
// namespace. One string keeps the parent's state trivial to wire up and
// matches how tags already round-trip through the rest of the dashboard.
const props = defineProps({ modelValue: { type: String, default: '' } })
const emit = defineEmits(['update:modelValue'])

const memories = useMemoriesStore()
const tagSettings = useTagSettingsStore()
const open = ref(false)
const query = ref('')
const root = ref(null)
const toggleBtn = ref(null)

function handleDocClick(e) {
  if (open.value && root.value && !root.value.contains(e.target)) open.value = false
}

onMounted(() => document.addEventListener('mousedown', handleDocClick))
onUnmounted(() => document.removeEventListener('mousedown', handleDocClick))

// Built from tags actually in use, not just the registered namespace list —
// a filter menu should offer what's on your memories today, not an aspirational
// schema. Registered namespaces still supply color/order for the ones in use.
const groups = computed(() => {
  const byNs = new Map()
  const bare = new Set()
  for (const m of memories.all) {
    for (const raw of m.tags || []) {
      const tag = raw.toLowerCase()
      const idx = tag.indexOf(':')
      if (idx === -1) {
        bare.add(tag)
        continue
      }
      const ns = tag.slice(0, idx)
      const value = tag.slice(idx + 1)
      if (!byNs.has(ns)) byNs.set(ns, new Set())
      byNs.get(ns).add(value)
    }
  }
  const namespaceOrder = Object.keys(tagSettings.namespaces)
  const nsNames = [...byNs.keys()].sort((a, b) => {
    const ia = namespaceOrder.indexOf(a)
    const ib = namespaceOrder.indexOf(b)
    if (ia !== -1 && ib !== -1) return ia - ib
    if (ia !== -1) return -1
    if (ib !== -1) return 1
    return a.localeCompare(b)
  })
  return {
    namespaces: nsNames.map(ns => ({ ns, values: [...byNs.get(ns)].sort() })),
    bare: [...bare].sort(),
  }
})

const filteredGroups = computed(() => {
  const q = query.value.trim().toLowerCase()
  if (!q) return groups.value
  return {
    namespaces: groups.value.namespaces
      .map(g => ({ ns: g.ns, values: g.ns.includes(q) ? g.values : g.values.filter(v => v.includes(q)) }))
      .filter(g => g.ns.includes(q) || g.values.length),
    bare: groups.value.bare.filter(t => t.includes(q)),
  }
})

const activeLabel = computed(() => props.modelValue || 'Filter by tag')

function select(value) {
  emit('update:modelValue', value)
  open.value = false
  query.value = ''
}

function clear() {
  emit('update:modelValue', '')
  // The × unmounts with the filter; keep keyboard focus on the filter button.
  toggleBtn.value?.focus()
}

// Escape closes the open menu and stops there (GraphView closes its detail
// panel on an Escape that reaches it); once closed, Escape bubbles as usual.
function onEscape(e) {
  if (!open.value) return
  e.stopPropagation()
  open.value = false
  toggleBtn.value?.focus()
}

function toggle() {
  open.value = !open.value
  if (open.value) query.value = ''
}
</script>

<template>
  <div class="relative w-fit max-w-full" ref="root" @keydown.esc="onEscape">
    <!-- The clear × is a sibling, not a child: a button inside a button can't be reached by Tab. -->
    <button ref="toggleBtn" class="hm-btn hm-btn-sm" :class="modelValue ? 'hm-btn-default' : 'hm-btn-ghost'"
      :style="`font-family:var(--hm-font-mono); max-width:100%${modelValue ? '; padding-right:28px' : ''}`" @click="toggle">
      <span style="overflow:hidden; text-overflow:ellipsis; white-space:nowrap">{{ activeLabel }}</span>
    </button>
    <button v-if="modelValue" type="button" class="tag-filter-clear inline-flex items-center" aria-label="Clear tag filter" @click="clear">
      <span class="material-symbols-outlined text-[13px]!" aria-hidden="true">close</span>
    </button>

    <div v-if="open" class="tag-filter-menu">
      <input class="hm-input mb-2" style="font-size:var(--fs-caption)" v-model="query" placeholder="Search tags…" aria-label="Search tags" autofocus />

      <div v-if="!filteredGroups.namespaces.length && !filteredGroups.bare.length"
        style="font-size:var(--fs-micro); color:var(--hm-text-tertiary); padding:6px 2px">
        No tags match.
      </div>

      <div v-for="g in filteredGroups.namespaces" :key="g.ns" class="mb-2">
        <button class="tag-filter-row" @click="select(`${g.ns}:*`)">
          <TagChip :tag="`${g.ns}:*`" />
          <span style="font-size:var(--fs-micro); color:var(--hm-text-tertiary)">any value</span>
        </button>
        <button v-for="v in g.values" :key="v" class="tag-filter-row" @click="select(`${g.ns}:${v}`)">
          <TagChip :tag="`${g.ns}:${v}`" />
        </button>
      </div>

      <div v-if="filteredGroups.bare.length">
        <button v-for="t in filteredGroups.bare" :key="t" class="tag-filter-row" @click="select(t)">
          <TagChip :tag="t" />
        </button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.tag-filter-clear {
  position: absolute;
  right: 10px;
  top: 50%;
  transform: translateY(-50%);
  color: var(--hm-text-tertiary);
  line-height: 1;
  padding: 0 1px;
}

.tag-filter-clear:hover {
  color: var(--hm-text-primary);
}

.tag-filter-menu {
  position: absolute;
  top: calc(100% + 4px);
  left: 0;
  z-index: 20;
  width: 240px;
  max-height: 340px;
  overflow-y: auto;
  padding: 8px;
  border-radius: 8px;
  border: 0.5px solid var(--hm-border-default);
  background: var(--hm-bg-overlay);
  box-shadow: 0 8px 24px color-mix(in srgb, var(--hm-bg-base) 70%, black);
}

.tag-filter-row {
  display: flex;
  align-items: center;
  gap: 6px;
  width: 100%;
  text-align: left;
  padding: 4px 4px;
  border-radius: 5px;
  background: transparent;
  border: none;
  cursor: pointer;
}

.tag-filter-row:hover {
  background: var(--hm-bg-elevated);
}
</style>
