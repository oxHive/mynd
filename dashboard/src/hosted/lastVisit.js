// The demo and the embed start fresh on every load. Call it before any store reads these.
export function forgetLastVisit() {
  try {
    for (const key of ['mynd.memories.drafts', 'mynd.graph.pinned', 'mynd.graph.camera']) localStorage.removeItem(key)
  } catch { /* storage unavailable */ }
}
