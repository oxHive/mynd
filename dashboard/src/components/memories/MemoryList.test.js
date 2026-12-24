import { expect, it } from 'vitest'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import MemoryList from './MemoryList.vue'
import { useMemoriesStore } from '../../stores/memories.js'

it('lists the memories the filters leave, and opens one', async () => {
  setActivePinia(createPinia())
  const memories = useMemoriesStore()
  memories.all = [{ id: 'm1', title: 'One', tags: ['project:a'] }, { id: 'm2', title: 'Two', tags: [] }]
  const wrapper = mount(MemoryList)
  const ids = () => wrapper.findAll('[data-memory-id]').map(c => c.attributes('data-memory-id'))
  expect(ids()).toEqual(['m1', 'm2'])
  memories.projectFilter = 'a'
  await wrapper.vm.$nextTick()
  expect(ids()).toEqual(['m1'])
  await wrapper.find('[data-memory-id="m1"]').trigger('click')
  expect(memories.selected.id).toBe('m1')
  memories.projectFilter = 'gone'
  await wrapper.vm.$nextTick()
  expect(wrapper.text()).toBe('No memories match your filter.')
})
