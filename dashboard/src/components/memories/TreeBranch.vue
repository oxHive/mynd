<script setup>
import { computed } from 'vue'
import { useMemoriesStore } from '../../stores/memories.js'
import { useTreesStore } from '../../stores/trees.js'
import { useUiStore } from '../../stores/ui.js'
import { treeKey } from '../../lib/tree.js'

const props = defineProps({
  node: { type: Object, required: true },
  project: { type: String, required: true },
  layer: { type: String, required: true },
  byId: { type: Map, required: true }, // the memories, by id
  flat: Boolean, // without what is under it
})
const memories = useMemoriesStore()
const trees = useTreesStore()
const ui = useUiStore()

const tree = computed(() => trees.get(props.project, props.layer))
const memory = computed(() => props.byId.get(props.node.id))
const selected = computed(() => memories.selected?.id === props.node.id)
const homes = computed(() => (props.node.homes || []).length)
const kids = computed(() => (
  props.flat ? [] : (tree.value.outline.children.get(props.node.id) ?? []).filter(n => tree.value.counts.get(n.id))
))
const count = computed(() => kids.value.reduce((n, kid) => n + tree.value.counts.get(kid.id), 0))

const key = computed(() => treeKey(props.project, props.layer, props.node.id))
const folded = computed(() => ui.treeFolded.has(key.value))
function toggle() {
  if (!ui.treeFolded.delete(key.value)) ui.treeFolded.add(key.value)
}
function open() {
  if (!memory.value) return
  trees.openedIn = { id: props.node.id, tree: treeKey(props.project, props.layer) }
  memories.select(memory.value)
}
// As on the cards: anything else is space, whose token is still --workspace.
const color = computed(() => `var(--${['personal', 'org'].includes(memory.value?.layer) ? memory.value.layer : 'workspace'})`)
</script>

<template>
  <li :class="{ ctree__branch: kids.length }">
    <div class="flex items-center">
      <button v-if="kids.length" type="button" class="ctree__arrow" :aria-expanded="!folded"
        :aria-label="`${folded ? 'Unfold' : 'Fold'} ${node.title}`" @click="toggle">
        <span class="material-symbols-outlined text-[18px]!" aria-hidden="true">expand_more</span>
      </button>
      <button type="button" class="ctree__row" :class="{ 'ctree__row--index': kids.length }" :data-memory-id="node.id"
        :aria-current="selected || undefined" @click="open">
        <span v-if="!kids.length" class="ctree__dot" :style="{ background: color }"></span>
        <span class="min-w-0">
          {{ node.title }}
          <span v-if="kids.length" class="ctree__n">{{ count }}</span>
          <span v-if="homes > 1" class="ctree__homes">filed under {{ homes }} indexes</span>
        </span>
      </button>
    </div>
    <ul v-if="kids.length && !folded" class="ctree__kids">
      <TreeBranch v-for="kid in kids" :key="kid.id" :node="kid" :project="project" :layer="layer" :by-id="byId" />
    </ul>
  </li>
</template>

<style scoped>
.ctree__kids {
  margin: 2px 0 0 11px;
  padding-left: 11px;
  border-left: 1px solid var(--line-strong);
}

.ctree__arrow {
  display: flex;
  flex: none;
  padding: 7px 3px;
  border-radius: 4px;
  color: var(--fg-muted);
}

.ctree__arrow[aria-expanded="false"] .material-symbols-outlined { transform: rotate(-90deg); }

.ctree__row {
  display: flex;
  min-width: 0;
  flex: 1;
  align-items: center;
  gap: 9px;
  padding: 8px 10px;
  border-radius: 4px;
  text-align: left;
  font-size: var(--fs-ui);
  color: var(--fg);
  overflow-wrap: anywhere;
}

.ctree__row--index {
  padding: 6px 4px;
  font-weight: 600;
}

.ctree__arrow:hover,
.ctree__row:hover { background: var(--chip); }

.ctree__row[aria-current] {
  background: var(--accent-tint);
  font-weight: 600;
  color: var(--fg-strong);
}

.ctree__dot {
  width: 9px;
  height: 9px;
  flex: none;
  border-radius: 50%;
}

.ctree__n,
.ctree__homes {
  margin-left: 8px;
  font-size: var(--fs-caption);
  font-weight: 400;
  color: var(--fg-muted);
}

.ctree__homes { font-size: var(--fs-micro); }

@media (forced-colors: active) {
  .ctree__row[aria-current] { outline: 2px solid Highlight; }
}
</style>
