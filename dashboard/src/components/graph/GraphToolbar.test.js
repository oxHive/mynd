import { describe, it, expect } from 'vitest'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import GraphToolbar from './GraphToolbar.vue'
import { useUiStore } from '../../stores/ui.js'
import { useGraphStore } from '../../stores/graph.js'
import { useMemoriesStore } from '../../stores/memories.js'

describe('GraphToolbar', () => {
  it('includes an Org layer tab when the org layer is configured', () => {
    setActivePinia(createPinia())
    useUiStore().orgInfo = { configured: true }
    const wrapper = mount(GraphToolbar, {
      global: { stubs: { TagFilter: true } },
    })
    expect(wrapper.text()).toContain('Org')
  })

  it('omits the Org layer tab when the org layer is not configured', () => {
    setActivePinia(createPinia())
    const wrapper = mount(GraphToolbar, {
      global: { stubs: { TagFilter: true } },
    })
    expect(wrapper.text()).not.toContain('Org')
  })

  it('labels the graph search (MYND-006)', () => {
    setActivePinia(createPinia())
    const wrapper = mount(GraphToolbar, {
      global: { stubs: { TagFilter: true } },
    })
    expect(wrapper.find('input').attributes('aria-label')).toBe('Find a memory in the graph')
  })

  it('the graph search is a standard field that filters as you type and selects the match on Enter (#211)', async () => {
    setActivePinia(createPinia())
    useMemoriesStore().all = [{ id: 'm1', title: 'Alpha note' }]
    const wrapper = mount(GraphToolbar, { global: { stubs: { TagFilter: true } } })
    const input = wrapper.find('input')
    expect(input.classes()).toContain('hm-input')
    await input.setValue('alpha')
    expect(useGraphStore().searchQuery).toBe('alpha')
    await input.trigger('keyup.enter')
    expect(useGraphStore().selectedNodeId).toBe('m1')
  })

  it('Enter skips matches the layer or tag filter dims on the canvas', async () => {
    setActivePinia(createPinia())
    useMemoriesStore().all = [
      { id: 'w1', title: 'Alpha', layer: 'workspace', tags: ['x'] },
      { id: 'p1', title: 'Alpha 2', layer: 'personal', tags: [] },
      { id: 'p2', title: 'Alpha 3', layer: 'personal', tags: ['x'] },
    ]
    const graph = useGraphStore()
    graph.layerFilter = 'personal'
    const wrapper = mount(GraphToolbar, { global: { stubs: { TagFilter: true } } })
    const input = wrapper.find('input')
    await input.setValue('alpha')
    await input.trigger('keyup.enter')
    expect(graph.selectedNodeId).toBe('p1')
    graph.tagFilter = 'x'
    await input.trigger('keyup.enter')
    expect(graph.selectedNodeId).toBe('p2')
  })

  it('resets the Org filter to All when the org layer goes away (MYND-014)', async () => {
    setActivePinia(createPinia())
    useUiStore().orgInfo = { configured: true }
    const w = mount(GraphToolbar, { global: { stubs: { TagFilter: true } } })
    useGraphStore().layerFilter = 'org'
    useUiStore().orgInfo = null
    await w.vm.$nextTick()
    expect(useGraphStore().layerFilter).toBe('all')
  })
})
