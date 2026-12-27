import { expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'

const { patchEdge } = vi.hoisted(() => ({ patchEdge: vi.fn() }))
vi.mock('../api/edges.js', () => ({ patchEdge }))

import { useGraphStore } from './graph.js'
import { useMemoriesStore } from './memories.js'

it('nextSuggestion walks the source memories and wraps', () => {
  setActivePinia(createPinia())
  const graph = useGraphStore()
  useMemoriesStore().all = ['m1', 'm2', 'm3'].map(id => ({ id, title: id, tags: [] }))
  expect(graph.nextSuggestion(null)).toBeNull()
  const edge = (source_id, status = 'pending') => ({ id: Math.random(), source_id, target_id: 'm3', status })
  graph.edges = [edge('m1'), edge('gone'), edge('m1'), edge('m3', 'active'), edge('m2')]
  expect(graph.nextSuggestion(null)).toBe('m1')
  expect(graph.nextSuggestion('m1')).toBe('m2')
  expect(graph.nextSuggestion('m2')).toBe('m1')
  expect(graph.nextSuggestion('m3')).toBe('m1') // has no suggestion of its own

  // With its last suggestion answered, the walk goes on from there.
  graph.edges = [edge('m1'), edge('m3')]
  expect(graph.nextSuggestion('m2')).toBe('m3')
})

it('a suggestion being answered is not answered again', async () => {
  setActivePinia(createPinia())
  const graph = useGraphStore()
  graph.edges = [{ id: 'e1', source_id: 'm1', target_id: 'm2', status: 'pending' }]
  let done
  patchEdge.mockImplementation(() => new Promise(resolve => { done = resolve }))
  const accepted = graph.resolveEdge('e1', 'active')
  await graph.rejectAllPending()
  expect(patchEdge.mock.calls).toEqual([['e1', { status: 'active' }]])
  done()
  expect(await accepted).toBe(true)
  expect(graph.resolving.size).toBe(0)
})
