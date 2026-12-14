// Keyboard navigation on the Graph canvas (MYND-007). Points are {id, x, y},
// y pointing down (canvas and world space share orientation).

const DIRS = { ArrowRight: [1, 0], ArrowLeft: [-1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }

// Nearest point ahead of `fromId` in the arrow's direction. Only points ahead
// count; score = distance along the arrow + 2 × sideways distance, lowest wins,
// so a straight-ahead neighbour beats a closer diagonal one.
export function nextInDirection(points, fromId, key) {
  const from = points.find(p => p.id === fromId)
  const dir = DIRS[key]
  if (!from || !dir) return null
  const [dx, dy] = dir
  let best = null
  let bestScore = Infinity
  for (const p of points) {
    if (p.id === fromId) continue
    const vx = p.x - from.x, vy = p.y - from.y
    const along = vx * dx + vy * dy
    if (along <= 0) continue
    const score = along + 2 * Math.abs(vx * dy - vy * dx)
    if (score < bestScore) { bestScore = score; best = p.id }
  }
  return best
}

// Where the cursor starts: the preferred node (the selection) if it's visible,
// else the visible node nearest `center`.
export function startNode(points, preferredId, center) {
  if (preferredId && points.some(p => p.id === preferredId)) return preferredId
  let best = null
  let bestDist = Infinity
  for (const p of points) {
    const d = (p.x - center.x) ** 2 + (p.y - center.y) ** 2
    if (d < bestDist) { bestDist = d; best = p.id }
  }
  return best
}

// The live-region sentence for the cursor node, in the design's wording.
export function announceNode({ title, layer, connections, cluster }) {
  const conns = `${connections} connection${connections === 1 ? '' : 's'}`
  return `${title}. ${layer} memory, ${conns}${cluster ? `, cluster ${cluster}` : ''}.`
}
