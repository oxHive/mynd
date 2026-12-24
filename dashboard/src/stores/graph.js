import { defineStore } from 'pinia'
import { ref, computed } from 'vue'
import * as api from '../api/edges.js'
import { useMemoriesStore } from './memories.js'
import { useUiStore } from './ui.js'

export const useGraphStore = defineStore('graph', () => {
  const edges = ref([])
  const zoom = ref(2)            // 1|2|3
  const selectedNodeId = ref(null)
  const selectedEdgeId = ref(null)
  const searchQuery = ref('')
  const layerFilter = ref('all') // 'all' | 'personal' | 'workspace'
  // '' (off), 'ns:*' (any value in namespace ns), 'ns:value', or a bare tag.
  // Set by TagFilter.vue, read by GraphCanvas.vue's node-dimming pass.
  const tagFilter = ref('')
  // Bumped by the toolbar's re-layout button; GraphCanvas watches it and
  // repacks the layout from scratch (clearing user-pinned positions).
  const relayoutSeq = ref(0)

  function requestRelayout() {
    relayoutSeq.value++
  }

  function matchesTagFilter(tags) {
    if (!tagFilter.value) return true
    const list = (tags || []).map(t => t.toLowerCase())
    if (tagFilter.value.endsWith(':*')) {
      const prefix = tagFilter.value.slice(0, -1)
      return list.some(t => t.startsWith(prefix))
    }
    return list.includes(tagFilter.value)
  }

  const pendingEdges = computed(() => edges.value.filter(e => e.status === 'pending'))
  const selectedEdge = computed(() => edges.value.find(e => e.id === selectedEdgeId.value) || null)

  function edgesFor(memoryId) {
    return edges.value.filter(e =>
      (e.source_id === memoryId || e.target_id === memoryId) &&
      e.status === 'active'
    )
  }

  async function fetchEdges() {
    const data = await api.listEdges()
    edges.value = data.edges ?? []
  }

  // Approving a suggested (pending) connection also embeds it as a mention
  // link in the source memory's content — the dashboard is what applies the
  // edit the agent only proposed, keeping the review step meaningful.
  // Resolves to false when it failed, after telling the user.
  async function resolveEdge(id, status) {
    const ui = useUiStore()
    const before = edges.value.find(e => e.id === id)
    try {
      await api.patchEdge(id, { status })
    } catch {
      ui.showToast(`Could not ${status === 'active' ? 'accept' : 'reject'} the suggestion`)
      return false
    }
    const idx = edges.value.findIndex(e => e.id === id)
    if (idx !== -1) edges.value[idx] = { ...edges.value[idx], status }

    if (status === 'active' && before?.status === 'pending' && before.link_text) {
      try {
        await useMemoriesStore().addLink(before.source_id, before)
      } catch {
        ui.showToast('Connection accepted, but its link could not be added to the text')
        return false
      }
    }
    return true
  }

  async function resolveAllPending(status) {
    for (const { id } of pendingEdges.value) {
      // It may have been resolved on its own while the earlier ones ran.
      if (pendingEdges.value.some(e => e.id === id)) await resolveEdge(id, status)
    }
  }

  const acceptAllPending = () => resolveAllPending('active')
  const rejectAllPending = () => resolveAllPending('rejected')

  return {
    edges, zoom, selectedNodeId, selectedEdgeId, searchQuery, layerFilter, tagFilter,
    relayoutSeq, requestRelayout,
    pendingEdges, selectedEdge, edgesFor, fetchEdges, resolveEdge,
    acceptAllPending, rejectAllPending, matchesTagFilter,
  }
})
