// Turns a memory_tree response into an outline. Nodes arrive in breadth-first
// order from the root, so the first node pointing at a memory is the one that
// reached it: the memory is placed there, once. That keeps a memory with
// several homes (or two indexes pointing at each other) from repeating or
// recursing forever. `unfiled` holds the memories no index reaches.
export function buildOutline(tree) {
  const nodes = tree.nodes || []
  const byId = new Map(nodes.map(n => [n.id, n]))
  const root = tree.root_id ? byId.get(tree.root_id) ?? null : null
  const children = new Map()
  const parents = new Map()
  for (const n of nodes) {
    if (!n.reachable) continue
    for (const p of n.pointers || []) {
      const target = byId.get(p.target_id)
      if (!target || !target.reachable || target === root || parents.has(target.id)) continue
      parents.set(target.id, n.id)
      if (!children.has(n.id)) children.set(n.id, [])
      children.get(n.id).push(target)
    }
  }
  return { root, children, parents, unfiled: nodes.filter(n => n.id !== root?.id && !n.reachable) }
}

// The indexes from the root down to a memory, without the root and the memory itself.
export function pathTo({ root, children, parents }, id) {
  const path = []
  for (let at = parents.get(id); at && at !== root?.id; at = parents.get(at)) {
    path.unshift({ id: at, title: children.get(parents.get(at)).find(n => n.id === at).title })
  }
  return path
}

// How many of `ids` are at or under each memory. 0: neither it nor anything under it matches.
export function countMatches({ root, children, unfiled }, ids) {
  const counts = new Map()
  const count = node => {
    let n = ids.has(node.id) ? 1 : 0
    for (const child of children.get(node.id) ?? []) n += count(child)
    counts.set(node.id, n)
    return n
  }
  if (root) count(root)
  unfiled.forEach(count)
  return counts
}

// Names a tree, or with `at` a place in it. The project goes last: only it can hold a space.
export const treeKey = (project, layer, at = '') => `${layer} ${at} ${project}`
