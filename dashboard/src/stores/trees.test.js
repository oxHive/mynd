import { beforeEach, expect, it, vi } from 'vitest'
import { flushPromises } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'

const api = vi.hoisted(() => ({ getProjectTree: vi.fn() }))
vi.mock('../api/memories.js', () => api)

import { useMemoriesStore } from './memories.js'
import { useTreesStore } from './trees.js'

const tree = title => ({ root_id: 'r', nodes: [{ id: 'r', title, homes: [], pointers: [], reachable: true }] })
const root = (project = 'a') => trees.get(project, 'workspace').outline?.root.title
const change = () => { memories.all = [...memories.all] }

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
