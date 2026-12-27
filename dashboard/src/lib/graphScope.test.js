import { expect, it } from 'vitest'
import { boxLabel, clusterCenters, shownIds } from './graphScope.js'

const memory = (id, project) => ({ id, tags: project ? [`project:${project}`] : [] })
const edge = (source_id, target_id, status) => ({ source_id, target_id, status })
const ms = [memory('a1', 'a'), memory('a2', 'a'), memory('b1', 'b'), memory('b2', 'b'), memory('c1', 'c'), memory('c2', 'c'), memory('n1')]
const es = [edge('a1', 'b1', 'active'), edge('a1', 'c1', 'pending'), edge('b1', 'b2', 'active'), edge('a2', 'c2', 'rejected')]

it('shows everything when no project is chosen', () => expect(shownIds(ms, es, null, 'a1')).toBeNull())
it('shows the project, plus the open memory and all it connects to', () => {
  expect([...shownIds(ms, es, 'a', 'a1')].sort()).toEqual(['a1', 'a2', 'b1', 'c1'])
  expect([...shownIds(ms, es, 'a', 'a2')].sort()).toEqual(['a1', 'a2'])
  expect([...shownIds(ms, es, 'a', null)].sort()).toEqual(['a1', 'a2'])
  expect([...shownIds(ms, es, 'a', 'b2')].sort()).toEqual(['a1', 'a2', 'b1', 'b2'])
})
it('knows "No project", and a project without memories', () => {
  expect([...shownIds(ms, es, '', undefined)]).toEqual(['n1'])
  expect([...shownIds(ms, es, 'gone', undefined)]).toEqual([])
})
it('labels a partly shown box', () => {
  expect(boxLabel('hivemind', 10, 10)).toBe('HIVEMIND · 10')
  expect(boxLabel('hivemind', 1, 10)).toBe('HIVEMIND · 1 of 10')
})
it('packs projects into circles that do not overlap', () => {
  const c = [...clusterCenters([['a', 40], ['b', 12], ['c', 3], [null, 15]], 800, 600).values()]
  expect(c).toHaveLength(4)
  for (const [i, p] of c.entries()) for (const q of c.slice(i + 1)) {
    expect(Math.hypot(p.x - q.x, p.y - q.y)).toBeGreaterThanOrEqual(p.r + q.r - 0.01)
  }
})
