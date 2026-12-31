import { describe, it, expect, beforeEach } from 'vitest'
import { setActivePinia, createPinia } from 'pinia'
import { useMemoriesStore } from './memories.js'

describe('memories store layerFilter', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('filters to only org-layer entries when layerFilter is "org"', () => {
    const memories = useMemoriesStore()
    memories.all = [
      { id: '1', title: 'a', content: '', tags: [], layer: 'space' },
      { id: '2', title: 'b', content: '', tags: [], layer: 'org' },
    ]
    memories.layerFilter = 'org'
    expect(memories.filtered.map((m) => m.id)).toEqual(['2'])
  })

  // Before spaces, the layer was called "workspace".
  it('reads a draft stashed before the rename as a space draft', () => {
    localStorage.setItem('mynd.memories.drafts', JSON.stringify({
      __new__: { title: 't', content: 'c', tags: [], layer: 'workspace' },
      mem_a: { title: 'a', content: 'edited', tags: [], base: { title: 'a', content: '', tags: [], layer: 'workspace' } },
    }))
    const memories = useMemoriesStore()
    memories.startNew()
    expect(memories.draft.layer).toBe('space')
    memories.select({ id: 'mem_a', title: 'a', content: '', tags: [], layer: 'space' })
    expect(memories.draft.base.layer).toBe('space')
    localStorage.clear()
  })
})
