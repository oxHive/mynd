import { forceSimulation, forceLink, forceManyBody, forceCollide } from 'd3-force'

// Degree is cached on each node (set in GraphCanvas's startSimulation whenever
// links change) instead of scanning the links on every call: this runs once
// per node per animation frame plus once per node per collision-force tick,
// so an O(links) scan here was the main cause of drag-time jank.
export function nodeRadius(n) {
  return Math.max(10, 10 + (n.__degree || 0) * 1.5)
}

// Half the on-screen width of a node's label (10px mono ≈ 6px/char, capped
// at the 20-char truncation draw() applies). Collision must reserve this
// space or labels stack on top of each other even when the hexes don't touch.
function labelHalfWidth(n) {
  return Math.min(n.title?.length || 0, 20) * 3
}

function collideRadius(n) {
  return Math.max(nodeRadius(n), labelHalfWidth(n)) + 14
}

export function layoutSimulation(nodes, links, centers) {
  return forceSimulation(nodes)
    // A link to another project barely pulls: as strong as the others, it stretches
    // both projects' boxes across the ones between them.
    .force('link', forceLink(links).id(d => d.id).distance(130)
      .strength(l => (l.source.__project === l.target.__project ? 0.3 : 0.02)))
    // distanceMax bounds charge to nearby nodes so repulsion stays local to
    // a cluster instead of pushing whole clusters apart from the packing
    // centers they were assigned.
    .force('charge', forceManyBody().strength(-350).distanceMax(350))
    // Per-node pull toward the node's packed cluster center: this is what
    // holds each project's nodes inside its own circle. As d3's forceX and
    // forceY, but reading the center every time, since separation moves it.
    .force('center', alpha => {
      for (const n of nodes) {
        const c = centers.get(n.__project)
        n.vx += (c.x - n.x) * 0.08 * alpha
        n.vy += (c.y - n.y) * 0.08 * alpha
      }
    })
    // Collision reserves label width, not just the hex: labels were the
    // thing actually overlapping at nodeRadius + 8.
    .force('collision', forceCollide().radius(collideRadius))
    .force('boxes', separation(nodes, centers))
}

// Groups nodes by their precomputed __project, null for none (set when nodes
// are built or patched). This runs every frame and every sim tick, so it must
// not redo the per-tag string scanning projectOf does.
export function groupByProject(list) {
  const groups = new Map()
  for (const n of list) {
    if (!groups.has(n.__project)) groups.set(n.__project, [])
    groups.get(n.__project).push(n)
  }
  return groups
}

const BOX_PAD = 30
export const LABEL_PAD = 10
const LABEL_TOP = 42 // above the highest node: the label is at most 32px
const LABEL_CHAR = 11 // one character of the label at 22px, its size at half zoom
const BOX_GAP = 24

function around(nodes, pad, padTop = pad) {
  const box = { x0: Infinity, y0: Infinity, x1: -Infinity, y1: -Infinity }
  for (const n of nodes) {
    const r = nodeRadius(n) + pad
    box.x0 = Math.min(box.x0, n.x - r)
    box.y0 = Math.min(box.y0, n.y - nodeRadius(n) - padTop)
    box.x1 = Math.max(box.x1, n.x + r)
    box.y1 = Math.max(box.y1, n.y + r)
  }
  return box
}

function boxOf(nodes, name, total) {
  const box = around(nodes, BOX_PAD, LABEL_TOP)
  const label = `${name} · ${total} of ${total}` // the longest it gets
  box.x1 = Math.max(box.x1, box.x0 + 2 * LABEL_PAD + label.length * LABEL_CHAR)
  return box
}

// A project's box, or the box of the `shown` part of it, which stays inside the whole one.
export function projectBox(name, all, shown = all) {
  const box = boxOf(shown, name, all.length)
  if (shown.length === all.length) return box
  const over = Math.max(0, box.x1 - boxOf(all, name, all.length).x1)
  return { ...box, x0: box.x0 - over, x1: box.x1 - over }
}

const moved = (b, dx, dy) => ({ x0: b.x0 + dx, y0: b.y0 + dy, x1: b.x1 + dx, y1: b.y1 + dy })
const overlap = (a, b, gap) => a.x0 < b.x1 + gap && b.x0 < a.x1 + gap && a.y0 < b.y1 + gap && b.y0 < a.y1 + gap

// The shortest move that takes `box` off all `others`. Past the outermost of them there is always room.
function wayOut(box, others) {
  if (!others.some(o => overlap(box, o, 0))) return [0, 0]
  // A little less than the gap, so rounding never makes a move that just fits fail.
  const clear = (dx, dy) => !others.some(o =>
    overlap(moved(box, dx, dy), o, BOX_GAP - 0.01))
  const dxs = [0, ...others.flatMap(o => [o.x0 - BOX_GAP - box.x1, o.x1 + BOX_GAP - box.x0])]
  const dys = [0, ...others.flatMap(o => [o.y0 - BOX_GAP - box.y1, o.y1 + BOX_GAP - box.y0])]
  let best = null, shortest = Infinity
  for (const dx of dxs) for (const dy of dys) {
    const d = Math.hypot(dx, dy)
    if (d < shortest && clear(dx, dy)) { best = [dx, dy]; shortest = d }
  }
  return best
}

// Pushes each pair of overlapping boxes apart by the shorter way, a few rounds
// over, so that neighbours give way to each other. Held ones stay.
function pushApart(boxes, gap) {
  for (let round = 0; round < 100; round++) {
    let done = true
    for (const [i, a] of boxes.entries()) for (const b of boxes.slice(i + 1)) {
      if (a.held && b.held) continue
      const x = Math.min(a.x1 - b.x0, b.x1 - a.x0) + gap
      const y = Math.min(a.y1 - b.y0, b.y1 - a.y0) + gap
      if (x < 0.01 || y < 0.01) continue
      done = false
      const [lo, hi, by] = x < y ? ['x0', 'x1', x] : ['y0', 'y1', y]
      const push = a[lo] + a[hi] < b[lo] + b[hi] ? by : -by
      const share = a.held ? 1 : b.held ? 0 : 0.5
      b[lo] += push * share; b[hi] += push * share
      a[lo] -= push * (1 - share); a[hi] -= push * (1 - share)
    }
    if (done) return
  }
}

// How far a free node of a project that is held in place has to move so that it
// does not stretch the project's box over another one.
function holdBack(node, box, others, gap) {
  const at = { x: node.x, y: node.y, __degree: node.__degree }
  for (const o of others) {
    const own = around([at], BOX_PAD, LABEL_TOP)
    const moves = []
    for (const [axis, lo, hi] of [['x', 'x0', 'x1'], ['y', 'y0', 'y1']]) {
      if (box[hi] <= o[lo]) moves.push([axis, Math.min(0, Math.max(box[hi], o[lo] - gap) - own[hi])])
      if (box[lo] >= o[hi]) moves.push([axis, Math.max(0, Math.min(box[lo], o[hi] + gap) - own[lo])])
    }
    if (!moves.length) continue // the fixed parts overlap already
    const [axis, by] = moves.reduce((a, b) => (Math.abs(b[1]) < Math.abs(a[1]) ? b : a))
    at[axis] += by
  }
  return at
}

// Where each project has to go so that no two boxes overlap, as { all, area, dx, dy }:
// the packed circles don't overlap, but boxes have corners. A project moves as a whole.
// One with a fixed node stays, and draws its free nodes in to `area`. Fixed nodes never
// move, so their boxes may still overlap. `area` is the project's box after the move.
function plan(nodes, gap) {
  const held = [], free = []
  for (const [name, all] of groupByProject(nodes)) {
    const fixed = all.filter(n => n.fx != null)
    if (!fixed.length) {
      // Memories without a project keep their own area: inside a box they would look like a part of it.
      const from = name ? boxOf(all, name, all.length) : around(all, 0)
      free.push({ ...from, name, all, from })
    } else if (name) held.push({ name, all, fixed, area: boxOf(fixed, name, all.length), dx: 0, dy: 0 })
  }
  for (const g of held) {
    const others = held.filter(o => o !== g).map(o => o.area)
    const members = [...g.fixed]
    for (const n of g.all) {
      if (n.fx != null) continue
      members.push(holdBack(n, g.area, others, gap))
      g.area = boxOf(members, g.name, g.all.length)
    }
  }
  const areas = held.map(g => g.area)
  pushApart([...areas.map(a => ({ ...a, held: true })), ...free], gap)
  return [...held, ...free.map(({ name, all, from, ...pushed }) => {
    // Hemmed in by fixed boxes, one can find no way by pushing: then it goes past them, from where it is now.
    const at = areas.some(o => overlap(pushed, o, 0)) ? from : pushed
    const [x, y] = wayOut(at, areas)
    const dx = at.x0 + x - from.x0, dy = at.y0 + y - from.y0
    const area = moved(from, dx, dy)
    areas.push(area)
    return { name, all, area, dx, dy }
  })]
}

// Moves the free nodes of a project the given part of the way to its area.
function drawIn({ all, area }, part) {
  for (const n of all) {
    if (n.fx != null) continue
    const own = n.__project ? around([n], BOX_PAD, LABEL_TOP) : around([n], 0)
    n.x += (Math.max(0, area.x0 - own.x0) + Math.min(0, area.x1 - own.x1)) * part
    n.y += (Math.max(0, area.y0 - own.y0) + Math.min(0, area.y1 - own.y1)) * part
  }
}

const COOL = 0.05 // by now the forces have shaped the projects
const GLIDE = 60 // steps

// Moves the projects apart once: they glide to where their boxes don't overlap, their
// centers with them, and from then on each one stays inside its area. Correcting every
// step from scratch instead made projects jump back and forth.
function separation(nodes, centers) {
  let projects = null, left = 0, last = Infinity
  return alpha => {
    if (alpha > last) projects = null // warmed up again, by a drag
    last = alpha
    if (alpha > COOL || nodes.every(n => n.fx != null)) return
    if (!projects) {
      projects = plan(nodes, BOX_GAP)
      left = GLIDE
    }
    for (const p of projects) {
      if (left) {
        const dx = p.dx / GLIDE, dy = p.dy / GLIDE
        for (const n of p.all) if (n.fx == null) { n.x += dx; n.y += dy }
        const c = centers.get(p.name)
        c.x += dx; c.y += dy
      }
      // While it glides, its area is as far ahead as the rest of the way.
      const ahead = Math.max(0, left - 1) / GLIDE
      drawIn({ all: p.all, area: moved(p.area, -p.dx * ahead, -p.dy * ahead) }, 1 / Math.max(left, 1))
    }
    left = Math.max(0, left - 1)
  }
}

// The last check, before the layout freezes: moves only what still overlaps.
export function clearOverlaps(nodes) {
  for (const p of plan(nodes, 1)) {
    for (const n of p.all) if (n.fx == null) { n.x += p.dx; n.y += p.dy }
    drawIn(p, 1)
  }
}
