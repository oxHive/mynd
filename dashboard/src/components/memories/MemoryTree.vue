<script setup>
import { computed } from 'vue'
import { useMemoriesStore } from '../../stores/memories.js'
import { useTreesStore } from '../../stores/trees.js'
import { useUiStore } from '../../stores/ui.js'
import { projectOf } from '../../lib/filter.js'
import { treeKey } from '../../lib/tree.js'
import TreeBranch from './TreeBranch.vue'

const props = defineProps({
  project: { type: String, required: true },
  layer: { type: String, required: true },
  label: { type: String, required: true },
})
const memories = useMemoriesStore()
const trees = useTreesStore()
const ui = useUiStore()

const tree = computed(() => trees.get(props.project, props.layer))
const outline = computed(() => tree.value?.outline)
const shown = nodes => nodes.filter(n => tree.value.counts.get(n.id))
const top = computed(() => (outline.value.root ? shown(outline.value.children.get(outline.value.root.id) ?? []) : []))
const unfiled = computed(() => shown(outline.value.unfiled))
const byId = computed(() => new Map(memories.all.map(m => [m.id, m])))
const place = computed(() => ({ project: props.project, layer: props.layer, byId: byId.value }))
const count = computed(() => {
  if (outline.value) return (tree.value.counts.get(outline.value.root?.id) ?? 0) + unfiled.value.length
  // Not loaded yet: what it will hold.
  return memories.filtered.filter(m => projectOf(m.tags) === props.project && (m.layer === 'org') === (props.layer === 'org')).length
})

const key = at => treeKey(props.project, props.layer, at)
const isOpen = at => !ui.treeFolded.has(key(at))
function toggle(at) {
  if (!ui.treeFolded.delete(key(at))) ui.treeFolded.add(key(at))
}
</script>

<template>
  <section :data-tree="key()">
    <h2>
      <button type="button" class="ctree__toggle ctree__project" :aria-expanded="isOpen()" @click="toggle()">
        <span class="material-symbols-outlined ctree__arrow text-[18px]!" aria-hidden="true">expand_more</span>
        <span class="material-symbols-outlined text-[20px]!" aria-hidden="true">folder_open</span>
        <span>{{ label }}</span>
        <span class="ctree__n">{{ count }}</span>
      </button>
    </h2>
    <div v-if="isOpen()" class="mt-1 mb-1.5 ml-5.5 flex flex-col gap-2">
      <div v-if="tree?.error" class="mx-1 flex items-center gap-3 text-caption text-danger">
        <p role="status" class="min-w-0 wrap-anywhere">{{ tree.loading ? 'Loading…' : `Could not load this tree: ${tree.error}` }}</p>
        <button type="button" class="hm-btn hm-btn-sm hm-btn-default" @click="trees.load(project, layer, true)">Retry</button>
      </div>
      <p v-else-if="!outline" class="mx-1 text-caption text-fg-muted">Loading…</p>
      <template v-if="outline">
        <p v-if="!outline.root" class="mx-1 text-caption text-fg-muted">
          No index yet. Run <code class="font-mono">/memory-audit</code> in this project to build one.
        </p>
        <ul v-else-if="tree.counts.get(outline.root.id)" class="ctree__top">
          <TreeBranch :node="outline.root" v-bind="place" flat />
          <TreeBranch v-for="node in top" :key="node.id" :node="node" v-bind="place" />
        </ul>
        <div v-if="unfiled.length">
          <h3 v-if="outline.root">
            <button type="button" class="ctree__toggle" :aria-expanded="isOpen('unfiled')" @click="toggle('unfiled')">
              <span class="material-symbols-outlined ctree__arrow text-[18px]!" aria-hidden="true">expand_more</span>
              <span>Not filed under any index</span>
              <span class="ctree__n">{{ unfiled.length }}</span>
            </button>
          </h3>
          <ul v-if="!outline.root || isOpen('unfiled')" class="ctree__list">
            <TreeBranch v-for="node in unfiled" :key="node.id" :node="node" v-bind="place" flat />
          </ul>
        </div>
      </template>
    </div>
  </section>
</template>

<style scoped>
.ctree__toggle {
  display: flex;
  width: 100%;
  align-items: center;
  gap: 4px;
  padding: 6px 2px;
  border-radius: 4px;
  text-align: left;
  font-size: var(--fs-ui);
  font-weight: 600;
  color: var(--fg);
  overflow-wrap: anywhere;
}

.ctree__project {
  gap: 7px;
  font-family: var(--font-headline);
  font-size: var(--fs-title);
  font-weight: 700;
  color: var(--fg-strong);
}

.ctree__toggle[aria-expanded="false"] .ctree__arrow { transform: rotate(-90deg); }

.ctree__n {
  margin-left: 4px;
  font-family: var(--font-body);
  font-size: var(--fs-caption);
  font-weight: 400;
  color: var(--fg-muted);
}

.ctree__top > :deep(.ctree__branch) { margin-block: 4px; }

.ctree__list {
  margin-left: 11px;
  padding-left: 11px;
  border-left: 1px solid var(--line-strong);
}
</style>
