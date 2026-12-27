<script setup>
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { useGraphStore } from '../../stores/graph.js'
import { useMemoriesStore } from '../../stores/memories.js'
import { useUiStore } from '../../stores/ui.js'
import { groupConnections, otherEnd } from '../../lib/connections.js'

const props = defineProps({ id: { type: String, required: true } }) // the open memory
const emit = defineEmits(['done']) // the last suggestion was answered, and the focus needs a place
const graph = useGraphStore()
const memories = useMemoriesStore()
const ui = useUiStore()
const root = ref(null)

const titles = computed(() => new Map(memories.all.map(m => [m.id, m.title])))
const titleOf = id => titles.value.get(id) || id
const connections = computed(() => groupConnections(graph.edges, props.id))
const suggestions = computed(() => graph.pendingEdges
  .filter(e => e.source_id === props.id || e.target_id === props.id)
  .map(edge => ({ edge, ...otherEnd(edge, props.id) })))

function open(id) {
  const memory = memories.all.find(m => m.id === id)
  if (memory) memories.select(memory)
}

// Lights the other memory up in the graph.
const point = id => { graph.pointedId = id }
// A row that goes away gets no mouseleave.
watch([suggestions, connections], rows => {
  if (graph.pointedId && !rows.flat().some(r => r.otherId === graph.pointedId)) point(null)
})
onBeforeUnmount(() => point(null))

async function resolve({ edge, otherId }, status, pressed) {
  const { id } = props
  const at = suggestions.value.findIndex(s => s.edge.id === edge.id)
  const ok = await graph.resolveEdge(edge.id, status)
  if (ok) ui.showToast(status === 'active' ? 'Connection accepted' : 'Suggestion rejected')
  await nextTick()
  if (!root.value || props.id !== id) return
  const focusLost = [document.body, pressed].includes(document.activeElement)
  if (suggestions.value.some(s => s.edge.id === edge.id)) { // it failed
    if (focusLost) pressed.focus()
    return
  }
  if (graph.pointedId === otherId) point(null)
  if (!focusLost) return
  const accepts = [...root.value.querySelectorAll('[data-accept]:not(:disabled)')]
  if (accepts.length) accepts[Math.min(at, accepts.length - 1)].focus()
  else emit('done')
}
</script>

<template>
  <div ref="root">
    <section v-if="suggestions.length" class="mb-6">
      <h3 class="hm-label">Suggested connections · {{ suggestions.length }}</h3>
      <ul class="flex flex-col gap-1.5">
        <li v-for="s in suggestions" :key="`${id} ${s.edge.id}`" class="flex flex-col gap-2 rounded-lg border border-gold-line bg-gold-soft px-2.5 py-2"
          @mouseenter="point(s.otherId)" @mouseleave="point(null)" @focusin="point(s.otherId)" @focusout="point(null)">
          <div class="flex flex-col items-start gap-1">
            <span class="rel rel--suggested">
              <span class="material-symbols-outlined text-[13px]!" aria-hidden="true">{{ s.out ? 'arrow_forward' : 'arrow_back' }}</span>{{ s.relationship }}
            </span>
            <button type="button" class="text-left text-ui font-semibold text-fg-strong wrap-anywhere hover:underline" @click="open(s.otherId)">{{ titleOf(s.otherId) }}</button>
          </div>
          <p v-if="s.edge.link_text" class="text-caption text-fg-muted wrap-anywhere">
            Accepting adds a link to {{ s.out ? "this memory's text" : `the text of "${titleOf(s.otherId)}"` }}.
          </p>
          <div class="flex justify-end gap-1.5">
            <button type="button" class="hm-btn hm-btn-ghost hm-btn-sm" :disabled="graph.resolving.has(s.edge.id)"
              :aria-label="`Reject connection to ${titleOf(s.otherId)}`" @click="resolve(s, 'rejected', $event.currentTarget)">Reject</button>
            <button type="button" class="hm-btn hm-btn-gold hm-btn-sm" data-accept :disabled="graph.resolving.has(s.edge.id)"
              :aria-label="`Accept connection to ${titleOf(s.otherId)}`" @click="resolve(s, 'active', $event.currentTarget)">Accept</button>
          </div>
        </li>
      </ul>
    </section>

    <section v-if="connections.length" class="mb-6">
      <h3 class="hm-label">Connections · {{ connections.length }}</h3>
      <ul class="flex flex-col gap-1.5">
        <li v-for="c in connections" :key="c.otherId"
          @mouseenter="point(c.otherId)" @mouseleave="point(null)" @focusin="point(c.otherId)" @focusout="point(null)">
          <button type="button" class="conn-row" @click="open(c.otherId)">
            <span class="flex min-w-0 flex-1 flex-col gap-1">
              <span class="truncate text-ui font-medium text-fg">{{ titleOf(c.otherId) }}</span>
              <span class="flex flex-wrap gap-1">
                <span v-for="l in c.links" :key="`${l.relationship} ${l.out}`" class="rel">
                  <span class="material-symbols-outlined text-[13px]!" aria-hidden="true">{{ l.out ? 'arrow_forward' : 'arrow_back' }}</span>{{ l.relationship }}
                </span>
              </span>
            </span>
            <span class="material-symbols-outlined text-[17px]! text-fg-faint" aria-hidden="true">chevron_right</span>
          </button>
        </li>
      </ul>
    </section>
  </div>
</template>

<style scoped>
.conn-row {
  display: flex;
  width: 100%;
  align-items: center;
  gap: 10px;
  padding: 9px 12px;
  border: 1px solid var(--line);
  border-radius: 4px;
  background: var(--card);
  text-align: left;
  transition: border-color .14s, background .14s;
}

.conn-row:hover {
  border-color: var(--line-strong);
  background: var(--card-hover);
}

.rel {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  padding: 2px 7px;
  border-radius: 2px;
  background: var(--accent-tint);
  font-size: var(--fs-micro);
  color: var(--accent);
  white-space: nowrap;
}

.rel--suggested { color: var(--fg-muted); }
</style>
