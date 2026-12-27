<script setup>
import { computed, nextTick, onMounted, ref, watch } from 'vue'
import { useMemoriesStore } from '../../stores/memories.js'
import { useTreesStore } from '../../stores/trees.js'
import { useUiStore } from '../../stores/ui.js'
import { projectOf } from '../../lib/filter.js'
import { groupMemories } from '../../lib/listGroups.js'
import { pathTo, treeKey } from '../../lib/tree.js'
import EmptyState from '../shared/EmptyState.vue'
import SkeletonCard from '../shared/SkeletonCard.vue'
import MemoryTree from './MemoryTree.vue'

const memories = useMemoriesStore()
const trees = useTreesStore()
const ui = useUiStore()
const root = ref(null)

const entry = (project, layer, label) => ({ project, layer, label, key: treeKey(project, layer) })
const groups = computed(() => groupMemories(memories.filtered, 'project', 0))
const outside = computed(() => groups.value.find(g => g.key === '')?.items.length ?? 0)
// The server has two trees per project: the org one, and one for personal and workspace memories together.
const shown = computed(() => groups.value.filter(g => g.key).flatMap(({ key, items }) => [
  ...(items.some(m => m.layer !== 'org') ? [entry(key, 'workspace', key)] : []),
  ...(ui.orgInfo?.configured && items.some(m => m.layer === 'org') ? [entry(key, 'org', `${key} (org)`)] : []),
]))
const treeOf = e => trees.get(e.project, e.layer)

const onScreen = computed(() => ui.activeView === 'memories')
// By key: `shown` is a new list on every keystroke in the search.
watch([onScreen, () => memories.all, () => shown.value.map(e => e.key).join('\n')], () => {
  if (onScreen.value) shown.value.forEach(e => trees.load(e.project, e.layer))
}, { immediate: true })

// A memory can be in the trees of two projects: it stays in the one it was opened in, unless it is asked for.
trees.openedIn = null

// The entry to show a memory in, its own project's first: undefined while that loads, null when no tree has it.
function entryWith(id) {
  const has = e => treeOf(e)?.counts?.get(id)
  const there = trees.openedIn?.id === id && ui.treeTarget !== id && shown.value.find(e => e.key === trees.openedIn.tree)
  if (there && has(there)) return there
  const memory = memories.all.find(m => m.id === id)
  const own = shown.value.find(e => e.project === projectOf(memory?.tags) && (e.layer === 'org') === (memory.layer === 'org'))
  if (own && has(own)) return own
  if ((own ? [own] : shown.value).some(e => treeOf(e)?.loading !== false)) return undefined
  return shown.value.find(has) ?? null
}

// Unfolds down to a memory and returns its row, if a tree shows it.
async function unfoldTo(id) {
  const at = id && entryWith(id) // no id: closing a new memory that was opened from nothing
  if (!at) return
  const { outline } = treeOf(at)
  const above = outline.unfiled.some(n => n.id === id) ? ['unfiled'] : pathTo(outline, id).map(i => i.id)
  for (const place of ['', ...above]) ui.treeFolded.delete(treeKey(at.project, at.layer, place))
  await nextTick()
  return rowIn([...root.value.querySelectorAll('[data-tree]')].find(el => el.dataset.tree === at.key), id)
}
const rowIn = (el, id) => el?.querySelector(`[data-memory-id="${id}"]`)

// The memory that was opened, until its tree is there to show it in.
const opened = ref(memories.selected?.id)
// The id, not the memory: a background refresh replaces the object and must not scroll.
watch(() => memories.selected?.id, id => { opened.value = id })

const ready = computed(() => {
  const id = ui.treeTarget ?? opened.value
  return id && onScreen.value && !memories.loading && entryWith(id) !== undefined ? id : null
})
async function show(id) {
  if (!id) return
  const focus = ui.treeTarget === id
  if (focus) trees.openedIn = null
  ui.treeTarget = null
  opened.value = null
  const row = await unfoldTo(id)
  row?.scrollIntoView?.({ block: 'nearest' })
  if (focus) row?.focus()
}
watch(ready, show, { flush: 'post' })
onMounted(() => show(ready.value))

// A refresh can move or remove what has focus. Runs before the page updates, to know what that was.
watch([() => memories.matchIds, () => shown.value.map(e => treeOf(e)?.outline)], async () => {
  const at = document.activeElement
  if (!root.value?.contains(at)) return
  const tree = at.closest('[data-tree]')
  const id = at.parentElement.querySelector(':scope > [data-memory-id]')?.dataset.memoryId
  await nextTick()
  if (document.activeElement !== document.body) return
  const next = at.isConnected ? at : (id && (rowIn(tree, id) ?? rowIn(root.value, id)))
  ;(next || (tree?.isConnected ? tree : root.value)?.querySelector('button'))?.focus({ preventScroll: true })
})

function showOutside() {
  ui.listGroupBy = 'project'
  ui.listTarget = ''
  ui.memoriesView = 'list'
}

defineExpose({ unfoldTo })
</script>

<template>
  <div ref="root" class="p-4">
    <SkeletonCard v-if="memories.loading" />
    <div v-else class="flex max-w-[640px] flex-col gap-3">
      <EmptyState v-if="!shown.length" class="py-6"
        :message="memories.filtering ? 'No project memories match your search or filters.' : 'No memory has a project tag yet.'" />
      <MemoryTree v-for="e in shown" :key="e.key" :project="e.project" :layer="e.layer" :label="e.label" />
      <p v-if="outside" class="mx-1 text-caption text-fg-muted">
        {{ outside }} {{ outside === 1 ? "memory isn't" : "memories aren't" }} in a project.
        <button type="button" class="font-semibold text-accent underline" @click="showOutside">Show in the list</button>
      </p>
    </div>
  </div>
</template>
