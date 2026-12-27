import { packSiblings } from 'd3-hierarchy'
import { inProject } from './filter.js'

// What the graph shows of the chosen project: its memories, plus the open one
// and all it connects to, wherever they live. null is everything.
export function shownIds(memories, edges, project, openId) {
  if (project === null) return null
  const ids = new Set(memories.filter(m => inProject(m.tags, project)).map(m => m.id))
  if (!openId) return ids
  ids.add(openId)
  for (const e of edges) {
    if (e.status !== 'active' && e.status !== 'pending') continue
    if (e.source_id === openId) ids.add(e.target_id)
    if (e.target_id === openId) ids.add(e.source_id)
  }
  return ids
}

export function boxLabel(name, shown, total) {
  return `${name.toUpperCase()} · ${shown === total ? total : `${shown} of ${total}`}`
}

// Non-overlapping cluster centers, one circle per project plus one for
// un-projected nodes (keyed null). d3.packSiblings guarantees the circles
// don't intersect, which is what keeps whole clusters from landing on top
// of each other: per-node forces alone can't prevent that.
const CLUSTER_NODE_SPACING = 65

export function clusterCenters(counts, w, h) {
  const circles = counts.map(([key, count]) => ({ key, r: CLUSTER_NODE_SPACING * Math.sqrt(count) + 80 }))
  packSiblings(circles)
  return new Map(circles.map(c => [c.key, { x: w / 2 + c.x, y: h / 2 + c.y, r: c.r }]))
}
