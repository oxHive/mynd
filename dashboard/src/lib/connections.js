// edge.relationship describes the target relative to the source (e.g.
// "parent" means the target is the source's parent). Seen from the target,
// it is flipped so it still describes the OTHER memory correctly.
const INVERSE_RELATIONSHIP = { parent: 'child', child: 'parent', sibling: 'sibling' }

// The memory at the other end of an edge of `id`, and what it is to `id`. `out`: the edge starts at `id`.
export function otherEnd(edge, id) {
  const out = edge.source_id === id
  return {
    otherId: out ? edge.target_id : edge.source_id,
    relationship: out ? edge.relationship : INVERSE_RELATIONSHIP[edge.relationship] ?? edge.relationship,
    out,
  }
}

// One entry per memory connected to `id`, with every different link between the two.
export function groupConnections(edges, id) {
  const rows = new Map()
  for (const edge of edges) {
    if (edge.status !== 'active' || (edge.source_id !== id && edge.target_id !== id)) continue
    const { otherId, relationship, out } = otherEnd(edge, id)
    if (!rows.has(otherId)) rows.set(otherId, { otherId, links: [] })
    const { links } = rows.get(otherId)
    if (!links.some(l => l.relationship === relationship && l.out === out)) links.push({ relationship, out })
  }
  return [...rows.values()]
}
