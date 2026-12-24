import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { nextTick } from 'vue'

const { searchMemories } = vi.hoisted(() => ({ searchMemories: vi.fn() }))
vi.mock('../api/memories.js', () => ({ searchMemories }))

import { useMemoriesStore } from './memories.js'

let memories

const mem = (id, tags = [], more = {}) => ({ id, title: id, content: '', tags, layer: 'workspace', ...more })
const ids = () => memories.filtered.map(m => m.id)
const open = id => memories.select(memories.all.find(m => m.id === id))
// What a page load would read back.
const reload = () => {
  setActivePinia(createPinia())
  memories = useMemoriesStore()
}

beforeEach(() => {
  localStorage.clear()
  searchMemories.mockReset()
  reload()
  memories.all = ['a', 'b', 'c'].map(id => mem(id))
})

describe('search and filters', () => {
  it('searches title, content and tags', () => {
    memories.all = [
      mem('t', [], { title: 'Rust notes' }), mem('c', [], { content: 'about rust' }), mem('g', ['lang:rust']), mem('x'),
    ]
    memories.searchQuery = ' RUST '
    expect(ids()).toEqual(['t', 'c', 'g'])
    expect([...memories.matchIds]).toEqual(['t', 'c', 'g'])
  })

  it('a tag expression matches more than 50 memories, without the server', () => {
    memories.all = Array.from({ length: 120 }, (_, i) => mem(`m${i}`, ['area:cli']))
    memories.searchQuery = 'tag:area:cli'
    expect(memories.filtered).toHaveLength(120)
    expect(searchMemories).not.toHaveBeenCalled()
  })

  it('an unfinished expression matches nothing and recovers', () => {
    memories.all = [mem('ab', ['a', 'b']), mem('a', ['a'])]
    memories.searchQuery = 'tag:a &'
    expect(memories.filtered).toEqual([])
    expect(memories.searchError).toBe('Unfinished tag expression')
    memories.searchQuery = 'tag:a & tag:b'
    expect(memories.searchError).toBe('')
    expect(ids()).toEqual(['ab'])
  })

  it.each([
    ['tag:a &', 'Unfinished'], ['tag:', 'Unfinished'], ['(tag:a', 'Unfinished'], ['(tag:a | ', 'Unfinished'], ['tag:a & !ta', 'Unfinished'],
    ['tag:a tag:b', 'Invalid'], ['tag:a)', 'Invalid'], ['(tag:a tag:b', 'Invalid'], ['tag:a & shop', 'Invalid'],
    ['('.repeat(33), 'Invalid'], ['tag:' + 'a'.repeat(1024), 'Invalid'],
  ])('says whether %j is unfinished or invalid', (query, kind) => {
    memories.searchQuery = query
    expect(memories.searchError).toBe(`${kind} tag expression`)
  })

  it('combines search, layer, project and tags', () => {
    memories.all = [
      mem('yes', ['project:a', 'x', 'y']), mem('tag', ['project:a', 'x']), mem('project', ['x', 'y']),
      mem('layer', ['project:a', 'x', 'y'], { layer: 'personal' }), mem('no', ['project:a', 'x', 'y']),
    ]
    Object.assign(memories, {
      searchQuery: '!tag:z', layerFilter: 'workspace', projectFilter: 'a', tagFilters: ['x', 'y'], tagMatch: 'all',
    })
    expect(ids()).toEqual(['yes', 'no'])
    memories.projectFilter = ''
    expect(ids()).toEqual(['project'])
    expect(memories.passesFilters(memories.all[0])).toBe(true) // the project and search don't count here
    expect(memories.passesFilters(memories.all[1])).toBe(false)
  })

  it('counts matches in other projects', () => {
    memories.all = [mem('a1', ['project:a', 'rust']), mem('b1', ['project:b', 'rust']), mem('n1', ['rust'])]
    memories.projectFilter = 'a'
    expect(memories.elsewhere).toBe(0)
    memories.tagFilters = ['rust']
    expect(ids()).toEqual(['a1'])
    expect(memories.elsewhere).toBe(2)
    memories.projectFilter = null
    expect(memories.elsewhere).toBe(0)
  })

  it('lists projects once, sorted', () => {
    memories.all = [mem('1', ['project:b']), mem('2', ['project:a']), mem('3', ['project:b']), mem('4')]
    expect(memories.projects).toEqual(['a', 'b'])
  })

  it.each([
    ['searchQuery', 'x'], ['layerFilter', 'personal'], ['projectFilter', ''], ['tagFilters', ['x']],
  ])('%s counts as filtering until cleared', (name, value) => {
    expect(memories.filtering).toBe(false)
    memories[name] = value
    memories.tagMatch = 'all'
    expect(memories.filtering).toBe(true)
    memories.clearFilters()
    expect(memories.filtering).toBe(false)
    expect(memories.tagMatch).toBe('any')
    expect(ids()).toEqual(['a', 'b', 'c'])
  })

  it('an unsaved edit survives a filter change that hides its memory', () => {
    open('a')
    memories.draft.content = 'my edit'
    memories.layerFilter = 'personal'
    expect(ids()).toEqual([])
    expect(memories.selected.id).toBe('a')
    expect(memories.draft.content).toBe('my edit')
    expect(memories.dirty).toBe(true)
  })
})

describe('going back', () => {
  it('goes back through the memories visited, skipping deleted ones', () => {
    open('a'); open('b'); open('c')
    memories.all = memories.all.filter(m => m.id !== 'b')
    expect(memories.previous.id).toBe('a')
    memories.goBack()
    expect(memories.selected.id).toBe('a')
    expect(memories.previous).toBeNull()
  })

  it('never offers the open memory, also when the one between was deleted', () => {
    open('a'); open('a')
    expect(memories.previous).toBeNull()
    open('b'); open('a')
    expect(memories.previous.id).toBe('b')
    memories.all = memories.all.filter(m => m.id !== 'b')
    expect(memories.previous).toBeNull()
  })

  it('closing or starting a new memory forgets the trail', () => {
    open('a'); open('b')
    memories.select(null)
    expect(memories.previous).toBeNull()
    open('c')
    expect(memories.previous).toBeNull()
    open('a')
    memories.startNew()
    expect(memories.previous).toBeNull()
    open('b')
    expect(memories.previous).toBeNull()
  })

  it('keeps the unsaved edit of the memory it leaves', () => {
    open('a'); open('b')
    memories.draft.content = 'my edit'
    memories.goBack()
    expect(memories.selected.id).toBe('a')
    expect(memories.isDraft('b')).toBe(true)
    open('b')
    expect(memories.draft.content).toBe('my edit')
  })
})

it('reveal clears the filters only when they hide the memory', () => {
  memories.searchQuery = 'a'
  expect(memories.reveal('a')).toBe(true)
  expect(memories.searchQuery).toBe('a')
  expect(memories.reveal('gone')).toBe(false)
  expect(memories.selected.id).toBe('a')
  expect(memories.reveal('b')).toBe(true)
  expect(memories.filtering).toBe(false)
  expect(memories.selected.id).toBe('b')
})

it('opening the open memory again keeps the choice between two versions', () => {
  open('a')
  memories.draft.content = 'my edit'
  memories.conflict = mem('a', [], { content: 'changed elsewhere' })
  open('a')
  expect(memories.conflict?.content).toBe('changed elsewhere')
  expect(memories.draft.content).toBe('my edit')
})

describe('a new memory in the chosen project', () => {
  const stored = () => JSON.parse(localStorage.getItem('mynd.memories.drafts') ?? '{}')

  beforeEach(() => {
    memories.projectFilter = 'wardn'
    memories.startNew()
  })

  it('an untouched new memory is not a draft, even with the project filled in', async () => {
    expect(memories.draft.tags).toEqual(['project:wardn'])
    expect(memories.hasNewDraft).toBe(false)
    await nextTick()
    expect(stored()).toEqual({})
    open('a')
    expect(memories.hasNewDraft).toBe(false)
    memories.projectFilter = 'other'
    memories.startNew()
    expect(memories.draft.tags).toEqual(['project:other'])
    memories.draft.title = 'x'
    expect(memories.hasNewDraft).toBe(true)
  })

  it.each([
    ['a title', d => { d.title = 'x' }],
    ['a tag', d => { d.tags = [...d.tags, 'topic:x'] }],
  ])('%s makes it one, and undoing that after a reload stops it', async (_, edit) => {
    edit(memories.draft)
    expect(memories.hasNewDraft).toBe(true)
    await nextTick()
    reload()
    expect(memories.hasNewDraft).toBe(true)
    memories.startNew()
    expect(memories.draft.tags).toContain('project:wardn')
    Object.assign(memories.draft, { title: '', tags: ['project:wardn'] })
    await nextTick()
    expect(memories.hasNewDraft).toBe(false)
    expect(stored()).toEqual({})
  })

  it('without a project, or with "No project", it starts without tags', () => {
    for (const project of [null, '']) {
      memories.projectFilter = project
      memories.startNew()
      expect(memories.draft.tags).toEqual([])
    }
  })
})
