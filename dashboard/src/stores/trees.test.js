import { beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'

const api = vi.hoisted(() => ({ getProjectTree: vi.fn() }))
vi.mock('../api/memories.js', () => api)

import { useMemoriesStore } from './memories.js'
import { useTreesStore } from './trees.js'

const tree = title => ({ root_id: 'r', nodes: [{ id: 'r', title, homes: [], pointers: [], reachable: true }] })
const root = (project = 'a') => trees.get(project, 'workspace').outline?.root.title
let edits = 0
const change = () => { memories.all = memories.all.map(m => ({ ...m, updated_at: ++edits })) }

let memories, trees, answers
beforeEach(() => {
  setActivePinia(createPinia())
  memories = useMemoriesStore()
  trees = useTreesStore()
  memories.all = [{ id: 'r', title: 'root', tags: ['project:a'] }]
  answers = []
  api.getProjectTree.mockReset().mockImplementation(() => new Promise((resolve, reject) => answers.push({ resolve, reject })))
})

it('loads once until the memories change, then again', async () => {
  expect(trees.get('a', 'workspace')).toBeUndefined()
  const loaded = trees.load('a', 'workspace')
  expect(trees.get('a', 'workspace')).toMatchObject({ outline: null, error: '', loading: true })
  answers[0].resolve(tree('one'))
  await loaded
  expect(trees.get('a', 'workspace').loading).toBe(false)
  await trees.load('a', 'workspace')
  expect(api.getProjectTree).toHaveBeenCalledTimes(1)

  change()
  const again = trees.load('a', 'workspace')
  expect(api.getProjectTree).toHaveBeenCalledTimes(2)
  expect(root()).toBe('one') // stays until the new one arrives
  answers[1].resolve(tree('two'))
  await again
  expect(root()).toBe('two')
})

it('an old answer never replaces a newer one', async () => {
  const loaded = trees.load('a', 'workspace')
  change()
  trees.load('a', 'workspace')
  answers[0].resolve(tree('old'))
  await flushPromises()
  answers[1].resolve(tree('new'))
  await loaded // not before the newer answer
  expect(root()).toBe('new')
  await flushPromises()
  expect(api.getProjectTree).toHaveBeenCalledTimes(2)
})

it('a burst of changes makes one request at a time per project', async () => {
  for (let i = 0; i < 10; i++) {
    trees.load('a', 'workspace')
    trees.load('b', 'workspace')
    change()
  }
  expect(api.getProjectTree.mock.calls).toEqual([['a', 'workspace'], ['b', 'workspace']])
  trees.load('a', 'workspace')
  answers[0].resolve(tree('one'))
  await flushPromises()
  expect(api.getProjectTree).toHaveBeenCalledTimes(3)
  expect(trees.get('a', 'workspace').loading).toBe(true)
  answers[2].resolve(tree('two'))
  await flushPromises()
  expect(api.getProjectTree).toHaveBeenCalledTimes(3)
  expect(root()).toBe('two')
})

it('keeps one project\'s error to itself', async () => {
  trees.load('a', 'workspace')
  trees.load('b', 'workspace')
  answers[0].reject(Object.assign(new Error('500 Oops'), { detail: 'database is locked' }))
  answers[1].resolve(tree('b root'))
  await flushPromises()
  expect(trees.get('a', 'workspace')).toMatchObject({ outline: null, error: 'database is locked', loading: false })
  expect(trees.get('b', 'workspace').error).toBe('')
  expect(root('b')).toBe('b root')

  // While nothing changed, only a retry asks again.
  await trees.load('a', 'workspace')
  expect(api.getProjectTree).toHaveBeenCalledTimes(2)
  trees.load('a', 'workspace', true)
  answers[2].resolve(tree('a root'))
  await flushPromises()
  expect(trees.get('a', 'workspace').error).toBe('')
  expect(root()).toBe('a root')

  // A failed refresh keeps the tree that was there.
  change()
  trees.load('a', 'workspace')
  answers[3].reject(new Error('gone'))
  await flushPromises()
  expect(trees.get('a', 'workspace').error).toBe('gone')
  expect(root()).toBe('a root')
})

it('keeps the org tree of a project apart', async () => {
  trees.load('a', 'org')
  answers[0].resolve(tree('org root'))
  await flushPromises()
  expect(trees.get('a', 'org').outline.root.title).toBe('org root')
  expect(trees.get('a', 'workspace')).toBeUndefined()
})

describe('a change reloads only the trees it can show in', () => {
  const id = n => `mem_${String(n).padStart(32, '0')}`
  const mem = (n, tags, content = '') => ({ id: id(n), title: `t${n}`, content, tags })
  const calls = () => api.getProjectTree.mock.calls.length
  const replace = (n, memory) => memories.all.map(m => (m.id === id(n) ? memory : m))

  beforeEach(async () => {
    // a's root points at 2, tagged with another project, and at 9, which is missing.
    memories.all = [mem(1, ['project:a']), mem(2, ['project:c']), mem(3, ['project:b']), mem(4, [])]
    api.getProjectTree.mockResolvedValue({ root_id: id(1), nodes: [
      { id: id(1), title: 't1', homes: [], pointers: [{ target_id: id(2), text: '' }], broken_pointers: [id(9)], reachable: true },
      { id: id(2), title: 't2', homes: [id(1)], pointers: [], reachable: true },
    ] })
    await trees.load('a', 'workspace')
  })

  it.each([
    ['nothing changed', () => [...memories.all], 1],
    ['a memory of another project changed', () => replace(3, mem(3, ['project:b'], 'new text')), 1],
    ['a memory of another project was added', () => [...memories.all, mem(5, ['project:b'])], 1],
    ['its own memory changed', () => replace(1, mem(1, ['project:a'], 'new text')), 2],
    ['a memory was added to the project', () => [...memories.all, mem(5, ['project:a'])], 2],
    ['a memory was tagged with the project', () => replace(4, mem(4, ['project:a'])), 2],
    ['a memory lost the project tag', () => replace(1, mem(1, [])), 2],
    ['a memory was deleted', () => memories.all.slice(1), 2],
    ['a memory it holds from another project changed', () => replace(2, { ...mem(2, ['project:c']), title: 'renamed' }), 2],
    ['a missing memory it points at came back', () => [...memories.all, mem(9, [])], 2],
    ['a memory outside now points into it', () => replace(4, mem(4, [], `[x](child:${id(2)})`)), 2],
  ])('%s', async (_, next, expected) => {
    memories.all = next()
    await trees.load('a', 'workspace')
    expect(calls()).toBe(expected)
  })

  it('a change is not forgotten after one that was skipped', async () => {
    memories.all = replace(3, mem(3, ['project:b'], 'x'))
    await trees.load('a', 'workspace')
    memories.all = replace(1, mem(1, ['project:a'], 'x'))
    await trees.load('a', 'workspace')
    expect(calls()).toBe(2)
  })

  it('always reloads when the list may leave memories out', async () => {
    memories.all = Array.from({ length: 1000 }, (_, i) => mem(i + 1, ['project:b']))
    await trees.load('a', 'workspace')
    memories.all = [...memories.all]
    await trees.load('a', 'workspace')
    expect(calls()).toBe(3)
  })

  it('reloads after an error, whatever changed', async () => {
    api.getProjectTree.mockRejectedValueOnce(new Error('down'))
    memories.all = replace(1, mem(1, ['project:a'], 'x'))
    await trees.load('a', 'workspace')
    expect(trees.get('a', 'workspace').error).toBe('down')
    memories.all = [...memories.all]
    await trees.load('a', 'workspace')
    expect(trees.get('a', 'workspace').error).toBe('')
  })
})
