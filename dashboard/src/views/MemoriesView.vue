<script setup>
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useAuditStore } from '../stores/audit.js'
import { useGraphStore } from '../stores/graph.js'
import { useMemoriesStore } from '../stores/memories.js'
import { useUiStore } from '../stores/ui.js'
import { dialogOpen } from '../lib/overlays.js'
import GraphCanvas from '../components/graph/GraphCanvas.vue'
import Legend from '../components/graph/Legend.vue'
import MiniCard from '../components/graph/MiniCard.vue'
import MemoriesToolbar from '../components/memories/MemoriesToolbar.vue'
import MemoryDetail from '../components/memories/MemoryDetail.vue'
import MemoryList from '../components/memories/MemoryList.vue'
import ProjectTrees from '../components/memories/ProjectTrees.vue'
import EmptyState from '../components/shared/EmptyState.vue'
import PendingBar from '../components/shared/PendingBar.vue'
import Tooltip from '../components/shared/Tooltip.vue'
import EmbedDetailsButton from '../hosted/EmbedDetailsButton.vue'

const audit = useAuditStore()
const graph = useGraphStore()
const memories = useMemoriesStore()
const ui = useUiStore()

const root = ref(null)
const toolbar = ref(null)
const left = ref(null)
const detail = ref(null)
const list = ref(null)
const tree = ref(null)
const canvasWrap = ref(null)
const canvasRef = ref(null)

// At this width the details cover the left side (MemoryDetail.vue has the same query).
const narrowWindow = window.matchMedia?.('(max-width: 960px)')
const narrow = ref(!!narrowWindow?.matches)
const onNarrowChange = e => { narrow.value = e.matches }

// The landing page's embed can hide the details of the open memory (MYND-028). It starts that way
// where they would cover the graph.
const embed = __HOSTED__ && ui.embed
const DetailsButton = __HOSTED__ ? EmbedDetailsButton : null // see AppSidebar.vue
const detailsHidden = ref(embed && narrow.value)
watch(() => memories.selected, open => { if (!open) detailsHidden.value = false })
const peek = computed(() => embed && detailsHidden.value && !!memories.selected)
const peekBtn = ref(null)

const detailsShown = computed(() => (!!memories.selected || memories.creatingNew) && !audit.panelOpen && !peek.value)
const covered = computed(() => narrow.value && detailsShown.value)

// Keeps focus on something the user can see. Runs before the page updates, to know where focus was.
watch([detailsShown, () => memories.selected?.id, covered], async ([shown], [, id]) => {
  const at = document.activeElement
  const fromDetails = detail.value.$el.contains(at)
  const fromLeft = left.value.contains(at)
  const fromPeek = !!peekBtn.value?.$el.contains(at)
  await nextTick()
  if (shown) {
    if (fromPeek) return detail.value.focusHide()
    // Its side was just covered, or the link that was followed is gone.
    if (fromLeft ? covered.value : fromDetails && document.activeElement === document.body) detail.value.focus()
  } else if (peek.value) {
    if (fromDetails) peekBtn.value.$el.focus()
  } else if (fromDetails || fromPeek) focusLeft(id)
})

async function focusLeft(id) {
  if (ui.memoriesView === 'graph') {
    if (canvasRef.value && memories.all.some(m => m.id === id && memories.passesFilters(m))) return canvasRef.value.focus(id)
  } else {
    // In a collapsed group or under a folded index it can't take focus.
    if (list.value?.reveal(id)) await nextTick()
    const el = tree.value ? await tree.value.unfoldTo(id) : left.value.querySelector(`[data-memory-id="${id}"]`)
    el?.focus()
    if (el && document.activeElement === el) return
  }
  toolbar.value.focusView()
}

// On document: before GraphCanvas's window handler, which leaves pan mode, and also when
// nothing has focus. Modals and the audit panel are outside this view and close themselves.
function onEscape(e) {
  if (e.key !== 'Escape' || ui.activeView !== 'memories' || !(detailsShown.value || peek.value)) return
  const t = e.target
  if (t !== document.body && !root.value.contains(t)) return
  if (dialogOpen()) return
  // Fields keep Escape for themselves.
  if (['INPUT', 'TEXTAREA', 'SELECT'].includes(t.tagName) || t.isContentEditable) return
  // One thing per Escape: this one leaves pan mode.
  if (ui.memoriesView === 'graph' && !covered.value && canvasRef.value?.panMode) return
  memories.select(null)
}

onMounted(() => {
  narrowWindow?.addEventListener('change', onNarrowChange)
  document.addEventListener('keydown', onEscape)
})
onBeforeUnmount(() => {
  narrowWindow?.removeEventListener('change', onNarrowChange)
  document.removeEventListener('keydown', onEscape)
})

const hoveredNode = ref(null)
const hoveredEdge = ref(null)
const mouseX = ref(0)       // viewport-space, for the fixed-position Tooltip
const mouseY = ref(0)
const wrapX = ref(0)        // canvas-wrap-relative, for the absolute-positioned MiniCard
const wrapY = ref(0)
const wrapBounds = ref({ w: 0, h: 0 })

function onCanvasMouseMove(e) {
  mouseX.value = e.clientX
  mouseY.value = e.clientY
  const rect = canvasWrap.value?.getBoundingClientRect()
  if (rect) {
    wrapX.value = e.clientX - rect.left
    wrapY.value = e.clientY - rect.top
    wrapBounds.value = { w: rect.width, h: rect.height }
  }
}

// Hover from the mouse, or from the keyboard cursor, which passes the node's
// canvas position (`at`) since there's no mouse position to place the card by.
function onNodeHover(node, at) {
  hoveredNode.value = node
  if (at) {
    wrapX.value = at.x
    wrapY.value = at.y
    wrapBounds.value = { w: canvasWrap.value.offsetWidth, h: canvasWrap.value.offsetHeight }
  }
}

const hoveredMemory = computed(() =>
  hoveredNode.value ? memories.all.find(m => m.id === hoveredNode.value.id) : null
)
const hoveredConnectionCount = computed(() =>
  hoveredNode.value ? graph.edgesFor(hoveredNode.value.id).length : 0
)
const tooltipText = computed(() => {
  if (hoveredEdge.value) return hoveredEdge.value.relationship || 'pending link'
  return ''
})
</script>

<template>
  <div ref="root" class="flex min-w-0 flex-1 flex-col overflow-hidden">
    <MemoriesToolbar ref="toolbar" />
    <PendingBar @done="toolbar.focusView()" @next="detailsHidden = false" @review="nextTick(() => detail.focusSuggestion())" />

    <div class="relative flex min-h-0 flex-1">
      <div ref="left" data-testid="left" class="flex min-w-0 flex-1 flex-col" :inert="covered">
        <!-- Stays mounted, so the graph keeps its layout and camera while List or Tree shows. -->
        <div v-show="ui.memoriesView === 'graph'" ref="canvasWrap" class="relative min-h-0 flex-1 overflow-hidden" @mousemove="onCanvasMouseMove">
          <EmptyState
            v-if="!memories.all.length"
            message="No connections to display."
            hint="Store some memories first; edges appear as they share tags or get linked."
          />
          <template v-else>
            <GraphCanvas ref="canvasRef" @node-hover="onNodeHover" @edge-hover="hoveredEdge = $event" />
            <div class="absolute bottom-3.5 right-3.5 z-[6] flex items-center gap-0.5 rounded-lg border border-line bg-card p-0.5">
              <button type="button" class="hm-iconbtn" title="Zoom out" aria-label="Zoom out" @click="graph.zoom = Math.max(1, graph.zoom - 1)">
                <span class="material-symbols-outlined" aria-hidden="true">remove</span>
              </button>
              <span class="min-w-[22px] text-center text-micro tabular-nums text-fg-muted">L{{ graph.zoom }}</span>
              <button type="button" class="hm-iconbtn" title="Reset zoom" aria-label="Reset zoom" @click="graph.zoom = 2">
                <span class="material-symbols-outlined" aria-hidden="true">fit_screen</span>
              </button>
              <button type="button" class="hm-iconbtn" title="Zoom in" aria-label="Zoom in" @click="graph.zoom = Math.min(3, graph.zoom + 1)">
                <span class="material-symbols-outlined" aria-hidden="true">add</span>
              </button>
              <button type="button" class="hm-iconbtn" title="Re-layout graph" aria-label="Re-layout graph" @click="graph.requestRelayout()">
                <span class="material-symbols-outlined" aria-hidden="true">refresh</span>
              </button>
            </div>
          </template>

          <MiniCard
            v-if="hoveredNode && hoveredMemory"
            :node="hoveredMemory"
            :x="wrapX"
            :y="wrapY"
            :connection-count="hoveredConnectionCount"
            :bounds="wrapBounds"
          />
        </div>
        <Legend v-if="ui.memoriesView === 'graph'" />

        <!-- Room for the Details button, or it covers what is at the top, such as Group by. -->
        <div v-else class="min-h-0 flex-1 overflow-y-auto" :class="peek && 'pt-13 scroll-pt-17'">
          <MemoryList v-if="ui.memoriesView === 'list'" ref="list" />
          <ProjectTrees v-else ref="tree" />
        </div>
      </div>

      <component :is="DetailsButton" v-if="peek" ref="peekBtn" :title="memories.selected.title" @click="detailsHidden = false" />
      <MemoryDetail v-show="detailsShown" ref="detail" :covering="narrow" @close="memories.select(null)" @hide="detailsHidden = true" />
    </div>

    <Tooltip :visible="!hoveredNode && !!hoveredEdge" :text="tooltipText" :x="mouseX" :y="mouseY" />
  </div>
</template>
