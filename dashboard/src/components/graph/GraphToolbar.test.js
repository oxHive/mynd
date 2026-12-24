import { describe, it, expect } from 'vitest'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import GraphToolbar from './GraphToolbar.vue'
import { useMemoriesStore } from '../../stores/memories.js'

describe('GraphToolbar', () => {
  it('labels the graph search (MYND-006)', () => {
    setActivePinia(createPinia())
    const wrapper = mount(GraphToolbar, {
      global: { stubs: { FilterMenu: true } },
    })
    expect(wrapper.find('input').attributes('aria-label')).toBe('Find a memory in the graph')
  })

  it('the graph search is a standard field that filters as you type and selects the match on Enter (#211)', async () => {
    setActivePinia(createPinia())
    useMemoriesStore().all = [{ id: 'm1', title: 'Alpha note' }]
    const wrapper = mount(GraphToolbar, { global: { stubs: { FilterMenu: true } } })
    const input = wrapper.find('input')
    expect(input.classes()).toContain('hm-input')
    await input.setValue('alpha')
    expect(useMemoriesStore().searchQuery).toBe('alpha')
    await input.trigger('keyup.enter')
    expect(useMemoriesStore().selected?.id).toBe('m1')
  })

  it('Enter skips matches the layer or tag filter dims on the canvas', async () => {
    setActivePinia(createPinia())
    const memories = useMemoriesStore()
    memories.all = [
      { id: 'w1', title: 'Alpha', layer: 'workspace', tags: ['x'] },
      { id: 'p1', title: 'Alpha 2', layer: 'personal', tags: [] },
      { id: 'p2', title: 'Alpha 3', layer: 'personal', tags: ['x'] },
    ]
    memories.layerFilter = 'personal'
    const wrapper = mount(GraphToolbar, { global: { stubs: { FilterMenu: true } } })
    const input = wrapper.find('input')
    await input.setValue('alpha')
    await input.trigger('keyup.enter')
    expect(memories.selected?.id).toBe('p1')
    memories.tagFilters = ['x']
    await input.trigger('keyup.enter')
    expect(memories.selected?.id).toBe('p2')
  })
})
