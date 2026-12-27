import { expect, it, vi } from 'vitest'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'

vi.mock('../../api/memories.js', () => ({
  getProjectTree: vi.fn(async () => ({
    root_id: 'r',
    nodes: [
      { id: 'r', title: 'mynd root', role: 'root', homes: [], reachable: true, pointers: [{ target_id: 'l', text: 'Leaf' }] },
      { id: 'l', title: 'leaf', role: null, homes: ['r'], reachable: true, pointers: [] },
    ],
  })),
}))

import MemoryTree from './MemoryTree.vue'
import { useMemoriesStore } from '../../stores/memories.js'
import { useTreesStore } from '../../stores/trees.js'

it('shows a loaded tree under its label: the root first, then what it points to', async () => {
  setActivePinia(createPinia())
  const memories = useMemoriesStore()
  memories.all = [
    { id: 'l', title: 'leaf', content: 'c', tags: ['project:mynd'], layer: 'personal' },
    { id: 'r', title: 'mynd root', content: 'c', tags: ['project:mynd'], layer: 'workspace' },
  ]
  const wrapper = mount(MemoryTree, { props: { project: 'mynd', layer: 'workspace', label: 'Mynd label' } })
  expect(wrapper.text()).toContain('Loading')
  await useTreesStore().load('mynd', 'workspace')

  expect(wrapper.find('h2').text()).toContain('Mynd label')
  const rows = wrapper.findAll('button[data-memory-id]')
  expect(rows.map(b => b.attributes('data-memory-id'))).toEqual(['r', 'l'])
  expect(wrapper.findAll('[data-memory-id] [style]').map(d => d.attributes('style'))).toEqual(['background: var(--workspace);', 'background: var(--personal);'])
  await rows[1].trigger('click')
  expect(memories.selected.id).toBe('l')
})
