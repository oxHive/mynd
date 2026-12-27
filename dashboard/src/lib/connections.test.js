import { expect, it } from 'vitest'
import { groupConnections } from './connections.js'

const edge = (source_id, target_id, relationship, status = 'active') =>
  ({ id: `${source_id}-${target_id}-${relationship}`, source_id, target_id, relationship, status })

it('gives one row per memory with an arrow per relationship', () => {
  const edges = [
    edge('m1', 'm2', 'sibling'), edge('m2', 'm1', 'child'), edge('m1', 'm2', 'sibling'),
    edge('m1', 'm3', 'parent', 'pending'), edge('m1', 'm4', 'parent', 'rejected'), edge('m2', 'm3', 'sibling'),
  ]
  expect(groupConnections(edges, 'm1')).toEqual([
    { otherId: 'm2', links: [{ relationship: 'sibling', out: true }, { relationship: 'parent', out: false }] },
  ])
})
