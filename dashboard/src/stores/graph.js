import { defineStore } from 'pinia'
import { ref, computed, reactive } from 'vue'
import * as api from '../api/edges.js'
import { useMemoriesStore } from './memories.js'
import { useUiStore } from './ui.js'

export const useGraphStore = defineStore('graph', () => {
  const edges = ref([])
  const zoom = ref(2)            // 1|2|3
  // Bumped by the toolbar's re-layout button; GraphCanvas watches it and
  // repacks the layout from scratch (clearing user-pinned positions).
  const relayoutSeq = ref(0)
  // The memory pointed at in the details' connections, lit up in the graph.
  const pointedId = ref(null)

  function requestRelayout() {
    relayoutSeq.value++
  }

  const resolving = reactive(new Set()) // ids of suggestions being answered: a second answer has to wait
  const pendingEdges = computed(() => edges.value.filter(e => e.status === 'pending'))

  function edgesFor(memoryId) {
    return edges.value.filter(e =>
      (e.source_id === memoryId || e.target_id === memoryId) &&
      e.status === 'active'
    )
  }

  // The next memory that suggests a connection, after `afterId` and around to the first.
  // By id: the order holds when `afterId` has no suggestion left.
  function nextSuggestion(afterId) {
    const known = new Set(useMemoriesStore().all.map(m => m.id))
    const sources = [...new Set(pendingEdges.value.map(e => e.source_id))].filter(id => known.has(id)).sort()
    return sources.find(id => id > afterId) ?? sources[0] ?? null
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
    if (resolving.has(id)) return false
    const ui = useUiStore()
    const before = edges.value.find(e => e.id === id)
    resolving.add(id)
    try {
      await api.patchEdge(id, { status })
    } catch {
      ui.showToast(`Could not ${status === 'active' ? 'accept' : 'reject'} the suggestion`)
      return false
    } finally {
      resolving.delete(id)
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
    edges, zoom, pointedId, relayoutSeq, requestRelayout,
    pendingEdges, nextSuggestion, edgesFor, fetchEdges, resolving, resolveEdge,
    acceptAllPending, rejectAllPending,
  }
})
