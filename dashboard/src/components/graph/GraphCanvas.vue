<script setup>
import { ref, watch, nextTick, onBeforeUnmount, onMounted, onUnmounted, computed } from 'vue'
import { zoom, zoomIdentity } from 'd3-zoom'
import { select } from 'd3-selection'
import { drag } from 'd3-drag'
import { useMemoriesStore } from '../../stores/memories.js'
import { useGraphStore } from '../../stores/graph.js'
import { inProject, projectOf } from '../../lib/filter.js'
import { LABEL_PAD, clearOverlaps, groupByProject, layoutSimulation, nodeRadius, projectBox } from '../../lib/graphLayout.js'
import { boxLabel, clusterCenters, shownIds } from '../../lib/graphScope.js'
import { readStored } from '../../lib/localStore.js'
import { dialogOpen } from '../../lib/overlays.js'
import { nextInDirection, startNode, announceNode } from '../../lib/graphNav.js'

const emit = defineEmits(['node-click', 'node-hover', 'edge-hover'])
const memories = useMemoriesStore()
const graph = useGraphStore()

const canvasEl = ref(null)
const panMode = ref(false)
const hoveredNodeId = ref(null)
let sim = null
let centers = new Map() // per project, where the layout pulls its memories
let rafId = null
let nodes = []
let links = []
let panning = false
let middlePanning = false
let lastMid = [0, 0]

const CAMERA_KEY = 'mynd.graph.camera'

function loadCamera() {
  try {
    const raw = readStored(CAMERA_KEY)
    if (raw) {
      const p = JSON.parse(raw)
      if (typeof p.x === 'number' && typeof p.y === 'number' && typeof p.k === 'number') return p
    }
  } catch { /* malformed storage, fall through to default */ }
  return { x: 0, y: 0, k: 1 }
}

function saveCamera({ x, y, k }) {
  if (memories.projectFilter !== null) return // the view of all projects is the one to keep
  localStorage.setItem(CAMERA_KEY, JSON.stringify({ x, y, k }))
}

const PINNED_KEY = 'mynd.graph.pinned'

function loadPinned() {
  try {
    const raw = readStored(PINNED_KEY)
    return raw ? JSON.parse(raw) : {}
  } catch {
    return {}
  }
}

function savePinnedPosition(id, x, y) {
  const all = loadPinned()
  all[id] = { x, y }
  localStorage.setItem(PINNED_KEY, JSON.stringify(all))
}

let transform = loadCamera()
// Without a remembered view, keep every memory in the window until the view is moved or a memory is clicked.
let autoFit = !readStored(CAMERA_KEY)
// The id of the memory opened last, or the one the keyboard cursor went to since. It stays
// in view, through every change of the layout and the window, until the view is moved by
// hand or a project is chosen or cleared.
let held = null
let allProjects = null // while a project is chosen: the camera to go back to, { view, autoFit }
let heading = null // where a move of our own is going
let zoomBehavior = null

// The camera, or where it will be once the move under way has arrived.
const aim = () => heading ?? { ...transform }
const sameView = (a, b) => a.x === b.x && a.y === b.y && a.k === b.k

function moveCamera({ x, y, k }, animate = false) {
  const canvas = canvasEl.value
  const sel = select(canvas)
  const to = zoomIdentity.translate(x, y).scale(k)
  const done = () => { heading = null }
  sel.interrupt() // first: it ends the move under way, and with it `heading`
  heading = to
  if (animate && canvas.clientWidth && !window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
    sel.transition().duration(250).call(zoomBehavior.transform, to).on('end.camera interrupt.camera cancel.camera', done)
  } else {
    sel.call(zoomBehavior.transform, to)
    done()
  }
}

function centerOn(node, k) {
  const { clientWidth: w, clientHeight: h } = canvasEl.value
  const to = { x: w / 2 - k * node.x, y: h / 2 - k * node.y, k }
  autoFit = false
  saveCamera(to)
  moveCamera(to, true)
}

function inView(node, { x, y, k }, margin) {
  const { clientWidth: w, clientHeight: h } = canvasEl.value
  const px = node.x * k + x, py = node.y * k + y
  return px >= margin && px <= w - margin && py >= margin && py <= h - margin
}

// The view that fits all memories, or those of the chosen project; null when there are none.
function fittedView() {
  const { clientWidth: w, clientHeight: h } = canvasEl.value
  const project = memories.projectFilter
  const list = project === null ? nodes : nodes.filter(n => inProject(n.tags, project))
  if (!list.length) return null
  const pad = 80 // node and label
  const areas = list.map(n => ({ x0: n.x - pad, y0: n.y - pad, x1: n.x + pad, y1: n.y + pad }))
  for (const [name, all] of groupByProject(list)) if (name) areas.push(projectBox(name, all))
  const left = Math.min(...areas.map(a => a.x0)), right = Math.max(...areas.map(a => a.x1))
  const top = Math.min(...areas.map(a => a.y0)), bottom = Math.max(...areas.map(a => a.y1))
  // A little less than the whole window, so that a box never touches its edge.
  const k = Math.max(0.2, Math.min(1, (w - 16) / (right - left), (h - 16) / (bottom - top)))
  return { x: w / 2 - k * (left + right) / 2, y: h / 2 - k * (top + bottom) / 2, k }
}

// The one rule for the camera, applied whenever the layout, the window, the open memory
// or the project changes: fit until the view is moved, and keep the held memory in view,
// and an open one readable. Returns whether the camera moves.
function placeCamera(animate) {
  if (!canvasEl.value?.clientWidth) return false // hidden: once it shows, the ResizeObserver calls this
  const was = aim()
  const to = (autoFit && fittedView()) || was
  const isOpen = held === memories.selected?.id
  const node = held && (isOpen || (kbActive.value && held === validCursor())) && nodes.find(n => n.id === held)
  if (node && isOpen && to.k < LABEL_MIN_SCALE) centerOn(node, 1)
  else if (node && !inView(node, to, isOpen ? EDGE_MARGIN : cursorMargin())) centerOn(node, to.k)
  else if (!sameView(to, was)) moveCamera(to, animate)
  return !sameView(aim(), was)
}

// The same, for a change that isn't a step of the layout.
function moveOn(animate) {
  if (placeCamera(animate)) handleMouseLeave() // or the card of what the mouse was on stays behind
  const id = kbActive.value && validCursor()
  const cursor = id && nodes.find(n => n.id === id)
  if (cursor && inView(cursor, aim(), 0)) showCard(cursor)
}

function showProject(project) {
  held = null
  if (project !== null) {
    allProjects ??= { view: aim(), autoFit }
    autoFit = true
    return
  }
  const { view, autoFit: fit } = allProjects
  allProjects = null
  autoFit = fit
  if (!fit) moveCamera(view, true)
}

// Single rAF gate for all redraw triggers (sim ticks, zoom, drag, filters).
function scheduleDraw() {
  if (rafId) cancelAnimationFrame(rafId)
  rafId = requestAnimationFrame(draw)
}

// getComputedStyle can force a style recalc; calling it every frame during a
// drag adds measurable jank. Cache the theme colors and invalidate only
// when the theme actually flips (theme store stamps data-theme on <html>).
let themeColors = null
function getThemeColors() {
  if (!themeColors) {
    const cs = getComputedStyle(document.documentElement)
    themeColors = {
      text: cs.getPropertyValue('--hm-text-primary').trim(),
      draft: cs.getPropertyValue('--hm-warning').trim(),
      halo: cs.getPropertyValue('--hm-bg-base').trim(),
      personal: cs.getPropertyValue('--personal').trim(),
      workspace: cs.getPropertyValue('--workspace').trim(),
      org: cs.getPropertyValue('--org').trim(),
      pending: cs.getPropertyValue('--gold').trim(),
      accent: cs.getPropertyValue('--accent').trim(),
    }
  }
  return themeColors
}

function toWorld(px, py) {
  return [(px - transform.x) / transform.k, (py - transform.y) / transform.k]
}

// clientX/Y → canvas CSS-px coords via the bounding-rect ratio. offsetX/Y is
// wrong here whenever layout scale ≠ visual scale — the app applies CSS zoom
// on <html> (font-scale setting), which shifted every hitbox by the zoom
// factor. The rect ratio is correct under CSS zoom and any devicePixelRatio.
function clientToCanvas(clientX, clientY) {
  const el = canvasEl.value
  const rect = el.getBoundingClientRect()
  return [
    (clientX - rect.left) / rect.width * el.offsetWidth,
    (clientY - rect.top) / rect.height * el.offsetHeight,
  ]
}

function clientToWorld(clientX, clientY) {
  const [px, py] = clientToCanvas(clientX, clientY)
  return toWorld(px, py)
}

function isEditableTarget(el) {
  return !!el && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.isContentEditable)
}

function handleKeydown(e) {
  // The canvas already used this key (Space opens the keyboard cursor's node).
  if (e.defaultPrevented) return
  // Not shown (List, Tree, another view), or covered by the details.
  if (canvasEl.value.offsetParent === null || canvasEl.value.closest('[inert]')) return
  if (isEditableTarget(document.activeElement)) return
  if (dialogOpen()) return
  if (e.code === 'Space') {
    // Space activates a focused control (button, select, link) and scrolls the details (a region).
    if (document.activeElement?.closest('[role="region"], button, select, a[href], summary, [role="button"], [role="tab"]')) return
    e.preventDefault()
    panMode.value = !panMode.value
  } else if (e.key === 'Escape') {
    panMode.value = false
  }
}

const shown = computed(() => shownIds(memories.all, graph.edges, memories.projectFilter, memories.selected?.id))
const isShown = n => !shown.value || shown.value.has(n.id)

const nodeData = computed(() =>
  memories.all.map(m => ({ id: m.id, title: m.title, layer: m.layer, tags: m.tags || [] }))
)

const linkData = computed(() =>
  graph.edges
    .filter(e => e.status === 'active' || e.status === 'pending')
    .map(e => ({ id: e.id, source: e.source_id, target: e.target_id, status: e.status, relationship: e.relationship }))
)

// Camera scale (d3 zoom `transform.k`) below which per-node text is too
// small to read on screen — swap to a single cluster label instead.
const LABEL_MIN_SCALE = 0.55

// Brighter, higher-contrast than the original muted set — at low alpha and
// 1px width the old colors (#5b8fd9/#c2634a/#9a63d6) were nearly indistinguishable
// from each other and from the background.
// parent and child share a color: the relationship field only records which
// end the edge was stored from ('parent' means target is source's parent,
// 'child' means target is source's child) — the arrowhead (drawn toward the
// child end) is what actually conveys direction, so two colors for the same
// relationship kind was redundant.
const RELATIONSHIP_COLORS = {
  parent: '#ff7a45',
  child: '#ff7a45',
  sibling: '#c084fc',
}
// Pre-existing edges whose relationship predates this taxonomy (shares_tag,
// applies_to, etc.) are left in the DB unmigrated — this is their fallback color.
const DEFAULT_EDGE_COLOR = '#9a9488'

function hitTestNode(wx, wy) {
  // Hit padding is specified in screen px and converted to world units via
  // the current zoom — a fixed world-space padding would shrink to a couple
  // screen pixels when zoomed out (world coords get compressed on screen),
  // making the hitbox feel inaccurate at low zoom.
  const pad = 6 / transform.k
  // Reverse order: nodes later in the array draw on top, so when hexes
  // overlap the click should land on the visible (topmost) one.
  for (let i = nodes.length - 1; i >= 0; i--) {
    const node = nodes[i]
    if (!isShown(node)) continue
    const r = nodeRadius(node) + pad
    const dx = wx - node.x, dy = wy - node.y
    if (dx * dx + dy * dy <= r * r) return node
  }
  return null
}

// The project cluster blob + label already identify which project a node
// belongs to — no need to repeat it as a per-node title prefix.
function nodeLabel(node) {
  return { isDraft: memories.isDraft(node.id), text: node.title }
}

// Truncates at the last word boundary at or before `max` instead of
// slicing mid-word — a hard character cut reads as a cut-off word
// ("preferen…"), a word-boundary cut reads as an intentionally shortened
// phrase. Falls back to a hard cut only if there's no space to break on
// (e.g. one long unbroken token).
function truncateLabel(text, max) {
  if (text.length <= max) return text
  const slice = text.slice(0, max)
  const lastSpace = slice.lastIndexOf(' ')
  const cut = lastSpace > max * 0.4 ? slice.slice(0, lastSpace) : slice
  return cut + '…'
}

// Stable pastel color per project name — same string always hashes to the
// same hue so a project's cluster color doesn't shuffle between renders.
const projectColorCache = new Map()
function projectColor(name) {
  if (projectColorCache.has(name)) return projectColorCache.get(name)
  let hash = 0
  for (let i = 0; i < name.length; i++) hash = (hash * 31 + name.charCodeAt(i)) >>> 0
  const hue = hash % 360
  projectColorCache.set(name, hue)
  return hue
}

// Draws the cluster as an axis-aligned rounded rect (dashed border) around a
// project's nodes, with the project name + count inside the top-left corner —
// a calculated bounding box instead of a hull-fitted blob, so it reads as a
// deliberate "group boundary" rather than an organic shape.
function drawClusterBox(ctx, name, all, members, hue, scale) {
  const { x0: minx, y0: miny, x1: maxx, y1: maxy } = projectBox(name, all, members)

  const radius = 14
  ctx.beginPath()
  ctx.moveTo(minx + radius, miny)
  ctx.arcTo(maxx, miny, maxx, maxy, radius)
  ctx.arcTo(maxx, maxy, minx, maxy, radius)
  ctx.arcTo(minx, maxy, minx, miny, radius)
  ctx.arcTo(minx, miny, maxx, miny, radius)
  ctx.closePath()

  ctx.fillStyle = `hsla(${hue}, 65%, 55%, 0.12)`
  ctx.fill()
  ctx.strokeStyle = `hsla(${hue}, 65%, 55%, 0.4)`
  ctx.lineWidth = 1.5
  ctx.setLineDash([5, 4])
  ctx.stroke()
  ctx.setLineDash([])

  // Counter-scale the font against the camera zoom so the label stays a
  // roughly constant, readable size on screen as the user scrolls in/out,
  // instead of shrinking or growing along with everything else in world space.
  // Canvas can't read CSS variables: 11 is --fs-micro, written literally.
  const screenPx = 11
  let worldPx = Math.min(32, screenPx / Math.max(scale, 0.05))
  const font = () => `bold ${worldPx}px "Hanken Grotesk", sans-serif`
  ctx.font = font()
  const label = boxLabel(name, members.length, all.length)
  // Zoomed far out, the label of a small box shrinks to stay inside it.
  worldPx *= Math.min(1, (maxx - minx - 2 * LABEL_PAD) / ctx.measureText(label).width)
  ctx.font = font()
  ctx.textAlign = 'left'
  ctx.textBaseline = 'alphabetic'
  ctx.fillStyle = `hsla(${hue}, 70%, 40%, 0.92)`
  ctx.fillText(label, minx + LABEL_PAD, miny + worldPx + 6)
}

// Draws a filled triangle at `tip`, oriented along the from->tip direction —
// used on parent/child edges to show which end is the child (arrow points
// away from the parent, toward the child), since edge color alone doesn't
// convey direction.
function drawArrowhead(ctx, from, tip, color) {
  const angle = Math.atan2(tip.y - from.y, tip.x - from.x)
  const size = 8
  ctx.beginPath()
  ctx.moveTo(tip.x, tip.y)
  ctx.lineTo(tip.x - size * Math.cos(angle - Math.PI / 6), tip.y - size * Math.sin(angle - Math.PI / 6))
  ctx.lineTo(tip.x - size * Math.cos(angle + Math.PI / 6), tip.y - size * Math.sin(angle + Math.PI / 6))
  ctx.closePath()
  ctx.fillStyle = color
  ctx.fill()
}

// Memories render as hexagonal cells — the honeycomb is the graph.
function traceHex(ctx, x, y, r) {
  ctx.beginPath()
  for (let i = 0; i < 6; i++) {
    const a = (Math.PI / 180) * (60 * i - 90)
    const px = x + r * Math.cos(a)
    const py = y + r * Math.sin(a)
    if (i === 0) ctx.moveTo(px, py)
    else ctx.lineTo(px, py)
  }
  ctx.closePath()
}

function draw() {
  const canvas = canvasEl.value
  if (!canvas) return
  const ctx = canvas.getContext('2d')
  // Backing store is devicePixelRatio-scaled for crisp text; camera math
  // stays in CSS px with the dpr factor baked into the base transform.
  const dpr = window.devicePixelRatio || 1
  ctx.setTransform(1, 0, 0, 1, 0, 0)
  ctx.clearRect(0, 0, canvas.width, canvas.height)

  ctx.save()
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
  ctx.translate(transform.x, transform.y)
  ctx.scale(transform.k, transform.k)

  // Below this camera scale, a 10px node label renders under ~5 screen
  // pixels — illegible. Swap per-node titles for one label per cluster.
  const showNodeLabels = transform.k >= LABEL_MIN_SCALE

  // Draw project clusters — soft outline behind everything else.
  for (const [name, all] of groupByProject(nodes)) {
    const members = all.filter(isShown)
    if (name && members.length) drawClusterBox(ctx, name, all, members, projectColor(name), transform.k)
  }

  // Neighbor highlight: hovering (falling back to the selected node) dims
  // every node/edge outside that node's 1-hop neighborhood, so the
  // relationship it participates in reads clearly against the rest of the graph.
  const kbId = kbActive.value ? validCursor() : null
  const openId = memories.selected?.id
  const activeId = hoveredNodeId.value || kbId || openId
  let activeNeighbors = null
  if (activeId) {
    activeNeighbors = new Set([activeId])
    for (const link of links) {
      const sId = link.source?.id, tId = link.target?.id
      if (sId === activeId) activeNeighbors.add(tId)
      if (tId === activeId) activeNeighbors.add(sId)
    }
  }

  // Draw edges — anchored to each node's boundary (not center) along the
  // line between the two centers, so they track node radius/position live.
  for (const link of links) {
    let sx = link.source?.x, sy = link.source?.y
    let tx = link.target?.x, ty = link.target?.y
    if (sx == null || tx == null || !isShown(link.source) || !isShown(link.target)) continue

    const dx = tx - sx, dy = ty - sy
    const dist = Math.hypot(dx, dy)
    if (dist > 0) {
      const ux = dx / dist, uy = dy / dist
      const sr = nodeRadius(link.source)
      const tr = nodeRadius(link.target)
      sx += ux * sr
      sy += uy * sr
      tx -= ux * tr
      ty -= uy * tr
    }

    ctx.beginPath()
    if (link.status === 'pending') {
      ctx.setLineDash([4, 4])
      ctx.strokeStyle = getThemeColors().pending
      ctx.globalAlpha = 0.75
      ctx.lineWidth = 2
    } else {
      ctx.setLineDash([])
      ctx.strokeStyle = RELATIONSHIP_COLORS[link.relationship] || DEFAULT_EDGE_COLOR
      ctx.globalAlpha = 0.6
      ctx.lineWidth = 2
    }
    if (activeNeighbors && !(activeNeighbors.has(link.source?.id) && activeNeighbors.has(link.target?.id))) {
      ctx.globalAlpha *= 0.12
    }
    // The connection pointed at in the details. Divided by k, as the ring below.
    const ends = [link.source.id, link.target.id]
    if (graph.pointedId && ends.includes(graph.pointedId) && ends.includes(openId)) {
      ctx.globalAlpha = 1
      ctx.lineWidth = 3.5 / transform.k
    }
    ctx.moveTo(sx, sy)
    ctx.lineTo(tx, ty)
    ctx.stroke()

    // relationship describes target relative to source (e.g. 'parent' means
    // target is source's parent) — see INVERSE_RELATIONSHIP in lib/connections.js.
    // Arrow always points at the child end, away from the parent end, so
    // direction reads correctly regardless of which side is source/target.
    if (link.status !== 'pending' && (link.relationship === 'parent' || link.relationship === 'child')) {
      const parentIsSource = link.relationship === 'child'
      const from = parentIsSource ? { x: sx, y: sy } : { x: tx, y: ty }
      const tip = parentIsSource ? { x: tx, y: ty } : { x: sx, y: sy }
      drawArrowhead(ctx, from, tip, ctx.strokeStyle)
    }

    ctx.globalAlpha = 1
    ctx.setLineDash([])
  }

  // Draw nodes
  const { text: textColor, draft: draftColor, halo: haloColor } = getThemeColors()
  for (const node of nodes) {
    if (!isShown(node)) continue
    const r = nodeRadius(node)
    const isSelected = openId === node.id
    const isPointed = graph.pointedId === node.id
    // In any project: what the open memory connects to is not dimmed for living elsewhere.
    const isMatch = isSelected || isPointed || memories.matchIdsAnywhere.has(node.id)
    const color = getThemeColors()[node.layer] || getThemeColors().personal

    // Ring for selected
    if (isSelected) {
      traceHex(ctx, node.x, node.y, r + 3.5)
      ctx.strokeStyle = color
      ctx.globalAlpha = 0.4
      ctx.lineWidth = 1.5
      ctx.stroke()
      ctx.globalAlpha = 1
    }

    const isNeighbor = !activeNeighbors || isPointed || activeNeighbors.has(node.id)

    traceHex(ctx, node.x, node.y, r)
    ctx.fillStyle = color
    ctx.globalAlpha = isSelected ? 1 : !isMatch ? 0.15 : !isNeighbor ? 0.12 : 0.72
    ctx.fill()
    ctx.globalAlpha = 1

    // Keyboard cursor ring (MYND-007): 2.5px --accent, 8px outside the node, at
    // full opacity even when search dims the node. Divided by k so it stays that
    // size on screen at every zoom.
    if (node.id === kbId || isPointed) {
      traceHex(ctx, node.x, node.y, r + 8 / transform.k)
      ctx.strokeStyle = getThemeColors().accent
      ctx.lineWidth = (isPointed ? 3.5 : 2.5) / transform.k
      ctx.stroke()
    }

    // Label at zoom >= 2, always for the selected node — suppressed once
    // the camera is zoomed out far enough that text would be illegible.
    if (showNodeLabels && ((graph.zoom >= 2 && isMatch && isNeighbor) || isSelected || node.id === activeId)) {
      const label = nodeLabel(node)
      const text = truncateLabel(label.text, 20)
      const draftPrefix = label.isDraft ? '[DRAFT] ' : ''
      // Canvas can't read CSS variables: 11px is --fs-micro, written literally.
      ctx.font = '11px "Hanken Grotesk", sans-serif'
      ctx.textAlign = 'left'
      const prefixWidth = draftPrefix ? ctx.measureText(draftPrefix).width : 0
      const textWidth = ctx.measureText(text).width
      const startX = node.x - (prefixWidth + textWidth) / 2
      const y = node.y + r + 13
      // Halo keeps labels legible where they cross edges or cluster fills.
      ctx.strokeStyle = haloColor
      ctx.lineWidth = 3
      ctx.lineJoin = 'round'
      if (draftPrefix) ctx.strokeText(draftPrefix, startX, y)
      ctx.strokeText(text, startX + prefixWidth, y)
      if (draftPrefix) {
        ctx.fillStyle = draftColor
        ctx.fillText(draftPrefix, startX, y)
      }
      ctx.fillStyle = textColor
      ctx.fillText(text, startX + prefixWidth, y)
    }
  }

  ctx.restore()
}

let lastTopologyKey = null
let settled = false // the layout has come to rest: from then on only new memories move

// A signature of node/link ids — cheap to compare so we can tell a real
// topology change (a memory or edge added/removed) apart from the SSE
// stream just handing us a same-content-but-new-reference array on every
// backend event. Recreating the simulation on every SSE tick reset alpha to
// 1 each time, which kept re-perturbing every unpinned node forever — most
// visible on edgeless nodes since they had only weak forces holding them,
// while linked nodes got pulled back into place by the link force.
function topologyKey() {
  const nodeIds = nodeData.value.map(n => n.id).sort().join(',')
  const linkIds = linkData.value.map(l => l.id).sort().join(',')
  return `${nodeIds}|${linkIds}`
}

// When node/link ids are unchanged, the sim keeps running on its existing
// arrays — but the store data may still have changed in place: a pending
// edge got accepted (same id, new status), or a memory's title/tags/layer
// got edited. Patch those fields onto the live sim objects so the render
// tracks the store without a full restart.
function syncData() {
  const nodeById = new Map(nodes.map(n => [n.id, n]))
  let regrouped = false
  for (const nd of nodeData.value) {
    const n = nodeById.get(nd.id)
    if (!n) continue
    n.title = nd.title
    n.layer = nd.layer
    n.tags = nd.tags
    const project = projectOf(nd.tags)
    if (project === n.__project) continue
    n.__project = project
    if (!centers.has(project)) centers.set(project, { x: n.x, y: n.y })
    regrouped = true
  }
  // Still settling: warm enough that the projects are moved apart (again), as they are now.
  if (regrouped && nodes.some(n => n.fx == null)) sim.nodes(nodes).alpha(Math.max(sim.alpha(), 0.1))
  if (settled) placeCamera(true)
  const linkById = new Map(links.map(l => [l.id, l]))
  for (const ld of linkData.value) {
    const l = linkById.get(ld.id)
    if (!l) continue
    l.status = ld.status
    l.relationship = ld.relationship
  }
  scheduleDraw()
}

// Once the layout settles every node gets pinned in place. From then on the
// simulation only ever repositions *new* nodes (everything pre-existing is
// fixed), so a drag or an SSE refresh can never make the rest of the graph
// drift — the main complaint with a permanently-live simulation.
function freezeLayout() {
  clearOverlaps(nodes)
  for (const n of nodes) {
    if (n.fx == null) { n.fx = n.x; n.fy = n.y }
  }
  placeCamera(settled)
  settled = true
  draw()
}

function startSimulation(force = false) {
  const key = topologyKey()
  if (!force && sim && key === lastTopologyKey) {
    syncData()
    return
  }
  lastTopologyKey = key

  if (sim) sim.stop()
  const canvas = canvasEl.value
  const w = canvas?.offsetWidth || 800
  const h = canvas?.offsetHeight || 600
  const pinned = loadPinned()

  const prevById = new Map(nodes.map(n => [n.id, n]))
  const staged = nodeData.value.map(n => ({ ...n, __project: projectOf(n.tags) }))
  centers = clusterCenters([...groupByProject(staged)].map(([project, all]) => [project, all.length]), w, h)
  // Where each project really is. Once at rest it stays there, whatever the new packing says.
  const middles = new Map([...groupByProject(nodes)].map(([project, all]) => [project, {
    x: all.reduce((sum, n) => sum + n.x, 0) / all.length,
    y: all.reduce((sum, n) => sum + n.y, 0) / all.length,
  }]))
  if (settled) for (const project of centers.keys()) if (middles.has(project)) centers.set(project, { ...middles.get(project) })

  nodes = staged.map(n => {
    const existing = prevById.get(n.id)
    if (existing) {
      return { ...n, x: existing.x, y: existing.y, vx: existing.vx, vy: existing.vy, fx: existing.fx, fy: existing.fy }
    }
    if (pinned[n.id]) {
      return { ...n, x: pinned[n.id].x, y: pinned[n.id].y, fx: pinned[n.id].x, fy: pinned[n.id].y }
    }
    // New node: seed in the middle of its project, or near its cluster center, so the settle
    // pass only has to resolve local overlap instead of hauling it across the canvas.
    const c = middles.get(n.__project) ?? centers.get(n.__project)
    return { ...n, x: c.x + (Math.random() - 0.5) * 60, y: c.y + (Math.random() - 0.5) * 60 }
  })

  // Drop links whose endpoints aren't in the node set. The DB cascades edge
  // deletes, but the dashboard refreshes memories and edges independently,
  // so there's a window where an edge references a just-deleted memory —
  // and d3.forceLink throws ("missing: <id>") on any unresolvable link,
  // which would kill the whole simulation.
  const nodeById = new Map(nodes.map(n => [n.id, n]))
  links = linkData.value
    .map(l => ({ ...l, source: nodeById.get(l.source), target: nodeById.get(l.target) }))
    .filter(l => l.source && l.target)

  for (const n of nodes) n.__degree = 0
  for (const l of links) {
    l.source.__degree++
    l.target.__degree++
  }

  sim = layoutSimulation(nodes, links, centers)
    .on('tick', () => {
      if (!settled) placeCamera()
      scheduleDraw()
    })
    .on('end', freezeLayout)
  // A few new memories: one smooth move now and one when they have found their place, instead of following each step.
  if (settled) placeCamera(true)
}

// Full re-layout on demand: forget pins (user drags included), repack the
// clusters, and let the simulation settle fresh.
function relayout() {
  localStorage.removeItem(PINNED_KEY)
  for (const n of nodes) { n.fx = null; n.fy = null }
  settled = false
  if (allProjects) autoFit = true // the chosen project's box moves
  startSimulation(true)
}

function handleClick(e) {
  // A click leaves keyboard mode: no ring, and Space toggles pan mode again.
  if (kbActive.value) { kbActive.value = false; scheduleDraw() }
  if (panMode.value) return
  const [mx, my] = clientToWorld(e.clientX, e.clientY)
  const node = hitTestNode(mx, my)
  if (node) {
    openMemory(node.id)
    emit('node-click', node.id)
    return
  }
  memories.select(null)
}

function ptSegDist(px, py, ax, ay, bx, by) {
  const dx = bx - ax, dy = by - ay
  if (dx === 0 && dy === 0) return Math.hypot(px - ax, py - ay)
  const t = Math.max(0, Math.min(1, ((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy)))
  return Math.hypot(px - ax - t * dx, py - ay - t * dy)
}

// ── Keyboard cursor (MYND-007) ──
// Arrows move a cursor between nodes the layer and tag filters don't dim;
// Enter (and Space, once in keyboard mode) opens it like a click.
const kbActive = ref(false)
const kbMsg = ref('')
let cursorId = null
let requestedId = null   // focus(nodeId)'s node: where the next placeCursor starts
const EDGE_MARGIN = 70

function openMemory(id) {
  const memory = memories.all.find(m => m.id === id)
  if (memory) memories.select(memory)
}

const canLandOn = n => isShown(n) && memories.passesFilters(n)

function visiblePoints() {
  return nodes.filter(n => n.x != null && canLandOn(n)).map(n => ({ id: n.id, x: n.x, y: n.y }))
}

function validCursor() {
  const node = cursorId && nodes.find(n => n.id === cursorId)
  return node && canLandOn(node) ? cursorId : null
}

// Fitted, the outer memories are near the edge but in view.
const cursorMargin = () => (autoFit ? 0 : EDGE_MARGIN)

function showCard(node) {
  const { x, y, k } = aim()
  emit('node-hover', node, { x: node.x * k + x, y: node.y * k + y })
}

function focusNode(id) {
  const node = nodes.find(n => n.id === id)
  const canvas = canvasEl.value
  if (!node || !canvas) return
  cursorId = id
  held = id
  if (!inView(node, aim(), cursorMargin())) centerOn(node, aim().k)
  showCard(node)
  kbMsg.value = announceNode({ title: node.title, layer: node.layer, connections: graph.edgesFor(id).length, cluster: projectOf(node.tags) })
  scheduleDraw()
}

// The start rule (MYND-007): the node focus() asked for, else the selection,
// else the node nearest the center; never a cursor left over from before.
function placeCursor() {
  const canvas = canvasEl.value
  const [x, y] = toWorld(canvas.clientWidth / 2, canvas.clientHeight / 2)
  const id = startNode(visiblePoints(), requestedId ?? memories.selected?.id, { x, y })
  requestedId = null
  if (id) focusNode(id)
}

function handleCanvasKeydown(e) {
  const arrow = e.key === 'ArrowRight' || e.key === 'ArrowLeft' || e.key === 'ArrowUp' || e.key === 'ArrowDown'
  // After a mouse click Space keeps toggling pan mode (handleKeydown); it opens nodes only in keyboard mode.
  if (!arrow && e.key !== 'Enter' && !(e.key === ' ' && kbActive.value)) return
  e.preventDefault()
  // The first key press after a mouse focus places the cursor; it doesn't move or open.
  const cur = kbActive.value ? validCursor() : null
  kbActive.value = true
  if (!cur) { placeCursor(); return }
  if (arrow) { focusNode(nextInDirection(visiblePoints(), cur, e.key) ?? cur); return }
  openMemory(cur)
  emit('node-click', cur)
}

function handleFocus() {
  // A mouse click focuses the canvas too: no cursor or ring until a key is pressed.
  if (!canvasEl.value.matches(':focus-visible')) return
  kbActive.value = true
  placeCursor()
}

function handleBlur() {
  // Switching windows leaves focus on the canvas: resume on the same node on return.
  requestedId = kbActive.value && document.activeElement === canvasEl.value ? validCursor() : null
  kbActive.value = false
  if (!hoveredNodeId.value) emit('node-hover', null)
  scheduleDraw()
}

// Focuses the canvas, optionally with the cursor on `nodeId` (MemoriesView uses
// this so closing the details never drops focus).
function focus(nodeId) {
  requestedId = nodeId || null
  canvasEl.value?.focus()
}
// panMode lets MemoriesView leave an Escape that exits pan mode to handleKeydown.
defineExpose({ focus, panMode })

// What the mouse or the cursor was on may be hidden now.
watch(shown, () => {
  const id = hoveredNodeId.value || (kbActive.value && cursorId)
  if (id && !isShown({ id })) handleMouseLeave()
  else if (hoveredEdge && !(isShown(hoveredEdge.source) && isShown(hoveredEdge.target))) hoverEdge(null)
})

let hoveredEdge = null
function hoverEdge(edge) {
  hoveredEdge = edge
  emit('edge-hover', edge)
}

function handleMouseLeave() {
  if (hoveredNodeId.value !== null) {
    hoveredNodeId.value = null
    scheduleDraw()
  }
  emit('node-hover', null)
  hoverEdge(null)
}

function handleMouseMove(e) {
  if (panMode.value) {
    canvasEl.value.style.cursor = panning ? 'grabbing' : 'grab'
    if (hoveredNodeId.value !== null) {
      hoveredNodeId.value = null
      scheduleDraw()
    }
    emit('node-hover', null)
    hoverEdge(null)
    return
  }
  const [mx, my] = clientToWorld(e.clientX, e.clientY)
  const foundNode = hitTestNode(mx, my)
  if (hoveredNodeId.value !== (foundNode?.id ?? null)) {
    hoveredNodeId.value = foundNode?.id ?? null
    scheduleDraw()
  }
  emit('node-hover', foundNode)

  let foundEdge = null
  if (!foundNode) {
    for (const link of links) {
      if (link.status !== 'pending' || !isShown(link.source) || !isShown(link.target)) continue
      const sx = link.source?.x, sy = link.source?.y
      const tx = link.target?.x, ty = link.target?.y
      if (sx == null || tx == null) continue
      if (ptSegDist(mx, my, sx, sy, tx, ty) <= 8) { foundEdge = link; break }
    }
  }
  hoverEdge(foundEdge)

  canvasEl.value.style.cursor = foundNode ? 'pointer' : 'default'
}

// Two-finger trackpad scroll fires as a plain (non-ctrl) wheel event —
// d3.zoom would normally treat that as zoom, same as mouse-wheel. In pan
// mode we want it to pan instead, so it's intercepted here and blocked from
// reaching d3.zoom's own wheel handler via the filter below. A trackpad
// pinch gesture still carries ctrlKey, so that's left alone to zoom.
function handleWheel(e) {
  if (!panMode.value || e.ctrlKey) return
  e.preventDefault()
  const newX = transform.x - e.deltaX
  const newY = transform.y - e.deltaY
  select(canvasEl.value).call(zoomBehavior.transform, zoomIdentity.translate(newX, newY).scale(transform.k))
}

// Middle-mouse-button drag pans regardless of pan-mode state — matches the
// convention in most canvas/design tools where the scroll-wheel click is a
// dedicated pan gesture independent of whichever tool is active.
function handleMouseDown(e) {
  autoFit = false
  held = null
  if (e.button !== 1) return
  e.preventDefault()
  middlePanning = true
  lastMid = [e.clientX, e.clientY]
  canvasEl.value.style.cursor = 'grabbing'
}

function handleWindowMouseMove(e) {
  if (!middlePanning) return
  const dx = e.clientX - lastMid[0]
  const dy = e.clientY - lastMid[1]
  lastMid = [e.clientX, e.clientY]
  const newX = transform.x + dx
  const newY = transform.y + dy
  select(canvasEl.value).call(zoomBehavior.transform, zoomIdentity.translate(newX, newY).scale(transform.k))
}

function handleWindowMouseUp(e) {
  if (e.button !== 1 || !middlePanning) return
  middlePanning = false
  canvasEl.value.style.cursor = panMode.value ? 'grab' : 'default'
}

let ro = null
let themeObserver = null
onMounted(() => {
  ro = new ResizeObserver(() => {
    const canvas = canvasEl.value
    if (!canvas) return
    const dpr = window.devicePixelRatio || 1
    canvas.width = canvas.offsetWidth * dpr
    canvas.height = canvas.offsetHeight * dpr
    // A resize doesn't change the graph — the settled (frozen) layout stays
    // where it is; just resize the backing store and repaint.
    if (!sim) startSimulation(true)
    moveOn()
    scheduleDraw()
  })
  ro.observe(canvasEl.value.parentElement)
  window.addEventListener('keydown', handleKeydown)
  canvasEl.value.addEventListener('wheel', handleWheel, { passive: false })
  canvasEl.value.addEventListener('mousedown', handleMouseDown)
  window.addEventListener('mousemove', handleWindowMouseMove)
  window.addEventListener('mouseup', handleWindowMouseUp)

  // Theme flips restyle CSS variables — drop the cached canvas colors and
  // repaint (the canvas doesn't react to CSS changes on its own).
  themeObserver = new MutationObserver(() => { themeColors = null; scheduleDraw() })
  themeObserver.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] })

  zoomBehavior = zoom()
    .scaleExtent([0.2, 5])
    // In pan mode, a plain wheel event (trackpad two-finger scroll) is
    // handled by handleWheel instead — only a ctrlKey wheel (pinch-zoom)
    // is left for d3.zoom to treat as zoom.
    .filter(event => {
      if (event.type === 'wheel') return !panMode.value || event.ctrlKey
      return panMode.value
    })
    .on('start', event => {
      if (panMode.value && event.sourceEvent?.type !== 'wheel') {
        panning = true
        canvasEl.value.style.cursor = 'grabbing'
      }
    })
    .on('zoom', event => {
      transform.x = event.transform.x
      transform.y = event.transform.y
      transform.k = event.transform.k
      if (!heading) { // moved by hand. Saved here: at the end of the gesture a project may have been chosen or cleared.
        autoFit = false
        held = null
        saveCamera(transform)
      }
      scheduleDraw()
    })
    .on('end', event => {
      if (event.sourceEvent?.type !== 'wheel') {
        panning = false
        if (panMode.value) canvasEl.value.style.cursor = 'grab'
      }
    })
  const sel = select(canvasEl.value)
  sel.call(zoomBehavior)
  // The starting view, not a move.
  moveCamera(transform)

  // Dragging never restarts the simulation: after freezeLayout every other
  // node is fixed, so moving one node just moves that node — its edges follow
  // in draw(), and nothing else can drift.
  const dragBehavior = drag()
    .filter(() => !panMode.value)
    .subject(event => {
      const [mx, my] = clientToWorld(event.sourceEvent.clientX, event.sourceEvent.clientY)
      return hitTestNode(mx, my)
    })
    .on('start', event => {
      if (!event.subject) return
      event.subject.__wasPinned = event.subject.fx != null
      event.subject.fx = event.subject.x
      event.subject.fy = event.subject.y
      event.subject.__dragStartScreen = [event.x, event.y]
      // `forceLink` has no distance cap (unlike charge's `distanceMax`), so
      // in a connected graph, dragging one node far enough visibly drags the
      // ENTIRE connected component along with it, edge by edge, well beyond
      // just the directly-linked neighbors -- confirmed by direct testing:
      // moving one degree-6 node 400px moved 36 of 39 other nodes, some by
      // 400+px, within a couple of ticks. Temporarily pin every other
      // unpinned node in place for the drag's duration so only the dragged
      // node visibly moves; they're released on drag end and ease into
      // their new equilibrium then, once, instead of continuously jostling
      // throughout the drag.
      for (const n of nodes) {
        if (n === event.subject || n.fx != null) continue
        n.__tempPinned = true
        n.fx = n.x
        n.fy = n.y
      }
      // Lower alphaTarget than d3's usual 0.3 default — 0.3 keeps the whole
      // simulation "hot" enough that neighboring nodes visibly jostle around
      // the dragged node every tick, which reads as clunky. 0.08 still lets
      // linked neighbors ease into the new position without the jitter.
      sim?.alphaTarget(0.08).restart()
    })
    .on('drag', event => {
      if (!event.subject) return
      const [wx, wy] = clientToWorld(event.sourceEvent.clientX, event.sourceEvent.clientY)
      event.subject.fx = wx
      event.subject.fy = wy
      event.subject.x = wx
      event.subject.y = wy
      scheduleDraw()
    })
    .on('end', event => {
      if (!event.subject) return
      sim?.alphaTarget(0)
      for (const n of nodes) {
        if (!n.__tempPinned) continue
        delete n.__tempPinned
        n.fx = null
        n.fy = null
      }
      const [sx, sy] = event.subject.__dragStartScreen || [event.x, event.y]
      const moved = Math.hypot(event.x - sx, event.y - sy) > 3
      const wasPinned = event.subject.__wasPinned
      delete event.subject.__dragStartScreen
      delete event.subject.__wasPinned
      if (moved) {
        savePinnedPosition(event.subject.id, event.subject.fx, event.subject.fy)
      } else if (!wasPinned) {
        event.subject.fx = null
        event.subject.fy = null
      }
    })
  sel.call(dragBehavior)
})

onBeforeUnmount(() => select(canvasEl.value).interrupt())
onUnmounted(() => {
  ro?.disconnect()
  themeObserver?.disconnect()
  sim?.stop()
  if (rafId) cancelAnimationFrame(rafId)
  window.removeEventListener('keydown', handleKeydown)
  canvasEl.value?.removeEventListener('wheel', handleWheel)
  canvasEl.value?.removeEventListener('mousedown', handleMouseDown)
  window.removeEventListener('mousemove', handleWindowMouseMove)
  window.removeEventListener('mouseup', handleWindowMouseUp)
})

watch([nodeData, linkData], () => startSimulation())
watch(() => graph.relayoutSeq, relayout)
watch([() => graph.zoom, () => graph.pointedId, () => memories.matchIdsAnywhere, () => memories.selected?.id, shown], scheduleDraw)
watch([() => memories.projectFilter, () => memories.selected?.id], ([project, id], [wasProject = null, wasId]) => {
  if (project !== wasProject) showProject(project)
  // Closed, the cursor is held in its place, unless the view was moved by hand.
  if (id !== wasId) held = id ?? (held && cursorId)
  nextTick(() => moveOn(true)) // only then have the details narrowed the canvas
}, { immediate: true, flush: 'post' })
</script>

<template>
  <canvas ref="canvasEl" class="graph-canvas w-full h-full block"
    style="background:var(--hm-bg-base)"
    tabindex="0" role="application" aria-roledescription="memory graph"
    aria-label="Memory graph" aria-describedby="graph-kb-help"
    @click="handleClick"
    @mousemove="handleMouseMove"
    @mouseleave="handleMouseLeave"
    @keydown="handleCanvasKeydown"
    @focus="handleFocus"
    @blur="handleBlur"
  ></canvas>
  <span id="graph-kb-help" class="sr-only">Use the arrow keys to move between memories, Enter to open one, and Escape to close it.</span>
  <div class="sr-only" aria-live="polite">{{ kbMsg }}</div>
  <div v-if="kbActive" class="kbhint" aria-hidden="true">
    <span><kbd>←</kbd><kbd>↑</kbd><kbd>↓</kbd><kbd>→</kbd> move</span>
    <span><kbd>Enter</kbd> open</span>
    <span><kbd>Esc</kbd> close</span>
  </div>
</template>

<style scoped>
/* Keyboard hint pill (MYND-007), shown only while the canvas has keyboard focus. */
.kbhint {
  position: absolute; left: 16px; bottom: 16px; z-index: 5;
  display: flex; align-items: center; gap: 14px; padding: 6px 12px;
  background: var(--card); border: 1px solid var(--line-strong); border-radius: 9999px;
  font-size: var(--fs-caption); color: var(--fg-muted); pointer-events: none; box-shadow: var(--shadow-sm);
}
.kbhint span { display: inline-flex; align-items: center; gap: 3px; }
/* Beside open details the pill and the zoom buttons don't fit on one row. */
@media (max-width: 1080px) { .kbhint { bottom: 62px; } }
.kbhint kbd {
  font-family: var(--font-mono); font-size: var(--fs-micro); line-height: 1;
  padding: 3px 5px; min-width: 18px; text-align: center;
  color: var(--fg); background: var(--chip); border: 1px solid var(--line-strong); border-radius: 3px;
}
</style>
