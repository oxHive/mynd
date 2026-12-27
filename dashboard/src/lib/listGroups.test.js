import { expect, it } from 'vitest'
import { groupMemories } from './listGroups.js'

const now = 1_800_000_000, day = 86_400
const m = (updated_at, more = {}) => ({ id: `m${updated_at}`, tags: [], updated_at, ...more })
const labels = groups => groups.map(g => g.label)

it('groups by project, alphabetically, No project last', () => {
  const list = [m(1), m(2, { tags: ['project:b'] }), m(3, { tags: ['project:a'] })]
  expect(labels(groupMemories(list, 'project', now))).toEqual(['a', 'b', 'No project'])
})

it('keeps a project named "No project" apart from the memories without one', () => {
  const got = groupMemories([m(1), m(2, { tags: ['project:No project'] })], 'project', now)
  expect(got.map(g => g.items.length)).toEqual([1, 1])
  expect(new Set(got.map(g => g.key)).size).toBe(2)
  expect(got.at(-1).items[0].id).toBe('m1')
})

it('groups by layer in the order Personal, Workspace, Org, without empty groups', () => {
  const list = [m(1, { layer: 'org' }), m(2, { layer: 'personal' })]
  expect(labels(groupMemories(list, 'layer', now))).toEqual(['Personal', 'Org'])
  expect(labels(groupMemories([...list, m(3, { layer: 'workspace' })], 'layer', now))).toEqual(['Personal', 'Workspace', 'Org'])
})

it('groups by last update', () => {
  const got = groupMemories([m(now - 30 * day - 1), m(now), m(now - 7 * day), m(now - 7 * day - 1)], 'updated', now)
  expect(got.map(g => [g.label, g.items.length])).toEqual([['Last 7 days', 2], ['Last 30 days', 1], ['Older', 1]])
})

it('returns one unlabelled group for none, in the given order', () => {
  const list = [m(2), m(1)]
  expect(groupMemories(list, 'none', now)).toEqual([{ key: '', label: '', items: list }])
  expect(groupMemories([], 'none', now)).toEqual([])
})
