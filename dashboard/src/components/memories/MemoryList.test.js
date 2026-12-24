import { describe, it, expect } from 'vitest'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import MemoryList from './MemoryList.vue'
import MemoryTree from './MemoryTree.vue'
import { useMemoriesStore } from '../../stores/memories.js'

describe('MemoryList', () => {
  it('shows the tree for the alphabetically first project when the tree chip is picked', async () => {
    setActivePinia(createPinia())
    useMemoriesStore().all = [
      { id: 'm1', title: 't1', content: 'c', tags: ['project:zeta'] },
      { id: 'm2', title: 't2', content: 'c', tags: ['project:alpha'] },
    ]
    const wrapper = mount(MemoryList, {
      global: { stubs: { FilterMenu: true, MemoryCard: true, SkeletonCard: true, MemoryTree: true } },
    })
    await wrapper.findAll('button').find(b => b.text() === 'tree').trigger('click')
    const tree = wrapper.findComponent(MemoryTree)
    expect(tree.exists()).toBe(true)
    expect(tree.props('project')).toBe('alpha')
  })

  it('labels the memory search (MYND-006)', () => {
    setActivePinia(createPinia())
    const wrapper = mount(MemoryList, {
      global: { stubs: { FilterMenu: true, MemoryCard: true, SkeletonCard: true } },
    })
    expect(wrapper.find('input').attributes('aria-label')).toBe('Search memories')
  })

  it('counts the memories a project filter leaves', async () => {
    setActivePinia(createPinia())
    const memories = useMemoriesStore()
    memories.all = [{ id: 'm1', title: 't1', tags: ['project:a'] }, { id: 'm2', title: 't2', tags: [] }]
    const wrapper = mount(MemoryList, {
      global: { stubs: { FilterMenu: true, MemoryCard: true, SkeletonCard: true } },
    })
    expect(wrapper.text()).toContain('2 memories')
    memories.projectFilter = 'a'
    await wrapper.vm.$nextTick()
    expect(wrapper.text()).toContain('1 of 2 memories')
  })
})
