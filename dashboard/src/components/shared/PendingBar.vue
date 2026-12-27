<script setup>
import { computed, nextTick } from 'vue'
import { useGraphStore } from '../../stores/graph.js'
import { useAuditStore } from '../../stores/audit.js'
import { useMemoriesStore } from '../../stores/memories.js'
import { useUiStore } from '../../stores/ui.js'
// done: the bar went away with the focus in it; next: Review next was pressed; review: the next suggestion is in the open memory
const emit = defineEmits(['done', 'next', 'review'])
const embed = __HOSTED__ && useUiStore().embed // a phone has room for Review next only (MYND-028)
const graph = useGraphStore()
const audit = useAuditStore()
const memories = useMemoriesStore()
const fixes = computed(() => audit.proposals.length)
const edges = computed(() => graph.pendingEdges.length)
const next = computed(() => graph.nextSuggestion(memories.selected?.id))

async function resolveAll(resolve) {
  await resolve()
  await nextTick()
  if (document.activeElement === document.body) emit('done')
}

function reviewNext() {
  emit('next')
  if (next.value === memories.selected?.id) emit('review')
  else memories.reveal(next.value)
}
</script>

<template>
  <div v-if="(fixes || edges) && !audit.panelOpen"
    class="flex shrink-0 items-center gap-2.5 border-b border-gold-line bg-gold-soft px-4 py-2 text-ui text-fg">
    <span class="material-symbols-outlined text-[18px]! text-gold" aria-hidden="true">auto_awesome</span>
    <span v-if="fixes">
      {{ fixes }} audit {{ fixes === 1 ? 'fix' : 'fixes' }}
      <template v-if="edges">and {{ edges }} connection {{ edges === 1 ? 'suggestion' : 'suggestions' }}</template>
      pending review
    </span>
    <span v-else><strong class="text-fg-strong">{{ edges }}</strong> suggested {{ edges === 1 ? 'connection' : 'connections' }}</span>
    <div class="ml-auto flex shrink-0 gap-2">
      <button v-if="fixes" type="button" class="hm-btn hm-btn-gold hm-btn-sm" @click="audit.openPanel()">Review</button>
      <template v-else>
        <button type="button" class="hm-btn hm-btn-ghost hm-btn-sm" :class="embed && 'max-[640px]:hidden'" @click="resolveAll(graph.rejectAllPending)">Reject all</button>
        <button type="button" class="hm-btn hm-btn-ghost hm-btn-sm" :class="embed && 'max-[640px]:hidden'" @click="resolveAll(graph.acceptAllPending)">Accept all</button>
        <button type="button" class="hm-btn hm-btn-gold hm-btn-sm" :disabled="!next" @click="reviewNext">Review next</button>
      </template>
    </div>
  </div>
</template>
