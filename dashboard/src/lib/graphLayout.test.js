import { expect, it } from 'vitest'
import { clusterCenters } from './graphScope.js'
import { clearOverlaps, groupByProject, layoutSimulation, projectBox } from './graphLayout.js'

// A small seeded generator, so a failing layout can be run again.
function randomFrom(seed) {
  let s = seed
  return () => (s = (s * 16807) % 2147483647) / 2147483647
}
const node = (id, project, x, y, fixed) => ({
  id, title: `Memory ${id}`, __project: project, __degree: 0, x, y, ...(fixed && { fx: x, fy: y }),
})
const boxes = nodes => [...groupByProject(nodes)].filter(([name]) => name).map(([name, all]) => projectBox(name, all))
const overlap = (a, b) => a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1
const overlaps = nodes => boxes(nodes).flatMap((a, i, list) => list.slice(i + 1).filter(b => overlap(a, b))).length
const positions = nodes => nodes.map(n => [n.x, n.y])

// Each project is a tree, like an index, and its root links to a memory of another project.
function layout(sizes, seed, { extra = [], loose = 6, pinned = 0 } = {}) {
  const random = randomFrom(seed)
  const counts = [...Object.entries(sizes), [null, loose]]
  const centers = clusterCenters(counts, 800, 600)
  for (const n of extra) centers.set(n.__project, n)
  const nodes = [...extra], links = []
  counts.forEach(([name, count], p) => {
    const c = centers.get(name)
    const own = Array.from({ length: count }, (_, i) =>
      node(`${name}${i}`, name, c.x + (random() - 0.5) * 60, c.y + (random() - 0.5) * 60))
    if (name) own.slice(1).forEach((n, i) => links.push({ source: own[Math.floor(i / 5)], target: n }))
    if (name && nodes.length) links.push({ source: own[0], target: nodes[Math.floor(random() * nodes.length)] })
    if (name && p < pinned) Object.assign(own.at(-1), { fx: c.x + c.r / 2, fy: c.y, x: c.x + c.r / 2, y: c.y })
    nodes.push(...own)
  })
  for (const l of links) { l.source.__degree++; l.target.__degree++ }
  return { nodes, sim: layoutSimulation(nodes, links, centers).stop() }
}

const middles = nodes => [...groupByProject(nodes).values()].map(all =>
  [all.reduce((sum, n) => sum + n.x, 0) / all.length, all.reduce((sum, n) => sum + n.y, 0) / all.length])
const furthest = (from, to) => Math.max(...to.map(([x, y], i) => Math.hypot(x - from[i][0], y - from[i][1])))

// As GraphCanvas does. Returns how far the project that moved most went in each step.
function settle({ nodes, sim }) {
  const steps = []
  let before = middles(nodes)
  while (sim.alpha() >= sim.alphaMin()) {
    sim.tick()
    const now = middles(nodes)
    steps.push(furthest(before, now))
    before = now
  }
  const last = positions(nodes)
  clearOverlaps(nodes)
  return { steps, lastCheck: furthest(last, positions(nodes)) }
}

// `count` projects of very different sizes, `total` memories in all. The last one is the largest.
function sizesOf(count, total, seed) {
  const random = randomFrom(seed)
  let left = total
  return Object.fromEntries(Array.from({ length: count }, (_, i) => {
    const size = i === count - 1 ? left : Math.max(1, Math.floor(left * (0.02 + random() * 0.12)))
    left -= size
    return [`project-${i}`, size]
  }))
}

const demo = { big: 40, teapot: 17, simmer: 10, homelab: 7, 'a-project-with-a-long-name': 1, tiny: 2, more: 12 }
it.each([
  ...[1, 2].map(seed => ['7 projects', demo, seed]),
  ...[1].map(seed => ['8 projects, 150 memories', sizesOf(8, 140, seed * 77), seed, { loose: 10 }]),
  ...[1].map(seed => ['12 projects, 300 memories', sizesOf(12, 280, seed * 77), seed, { loose: 20 }]),
  ...[1].map(seed => ['20 projects, 500 memories', sizesOf(20, 470, seed * 77), seed, { loose: 30 }]),
  ...[1].map(seed => ['12 projects, 4 with a pinned memory', sizesOf(12, 280, seed * 77), seed, { loose: 20, pinned: 4 }]),
])('settles without overlapping boxes, and without jumps: %s', (_, sizes, seed, options) => {
  const l = layout(sizes, seed, options)
  const pins = l.nodes.filter(n => n.fx != null).map(n => [n, n.x, n.y])
  const { steps, lastCheck } = settle(l)
  expect(overlaps(l.nodes)).toBe(0)
  expect(Math.max(...steps.slice(200))).toBeLessThan(10)
  expect(lastCheck).toBeLessThan(10)
  for (const [n, x, y] of pins) expect([n.x, n.y]).toEqual([x, y])
  // No memory without a project ends up in a project's box, where it would look like a part of it.
  for (const n of l.nodes) if (!n.__project) {
    expect(boxes(l.nodes).some(b => n.x > b.x0 && n.x < b.x1 && n.y > b.y0 && n.y < b.y1)).toBe(false)
  }
})

it('never moves a fixed memory, and leaves boxes of fixed memories overlapping', () => {
  const nodes = [node('a', 'a', 0, 0, true), node('b', 'b', 20, 20, true), node('c', 'c', 10, 10)]
  clearOverlaps(nodes)
  expect(positions(nodes).slice(0, 2)).toEqual([[0, 0], [20, 20]])
  const [a, b, c] = boxes(nodes)
  expect(overlap(a, c) || overlap(b, c)).toBe(false)
})

it('keeps a new memory of a settled project out of the box beside it', () => {
  const nodes = [node('a1', 'a', 0, 0, true), node('a2', 'a', 300, 0, true), node('b1', 'b', 600, 0, true), node('a3', 'a', 640, 10)]
  clearOverlaps(nodes)
  expect(overlaps(nodes)).toBe(0)
  const once = positions(nodes)
  clearOverlaps(nodes)
  expect(positions(nodes)).toEqual(once)
})

it('a new project finds room between settled ones', () => {
  const fixed = [[0, 0], [260, 0], [0, 140], [260, 140]].map(([x, y], i) => node(`p${i}`, `p${i}`, x, y, true))
  const l = layout({ fresh: 3 }, 1, { extra: fixed })
  settle(l)
  expect(overlaps(l.nodes)).toBe(0)
  expect(positions(l.nodes).slice(0, 4)).toEqual([[0, 0], [260, 0], [0, 140], [260, 140]])
})

it('the box has room for its label, and a part of the project stays inside the whole box', () => {
  const all = [node('a1', 'hivemind', 0, 0), node('a2', 'hivemind', 90, 200)]
  const whole = projectBox('hivemind', all)
  expect(whole.x1 - whole.x0).toBeGreaterThan(200)
  for (const n of all) {
    const part = projectBox('hivemind', all, [n])
    expect(part.x0).toBeGreaterThanOrEqual(whole.x0)
    expect(part.x1).toBeLessThanOrEqual(whole.x1)
    expect(part.y1 - part.y0).toBeLessThan(whole.y1 - whole.y0)
  }
})
