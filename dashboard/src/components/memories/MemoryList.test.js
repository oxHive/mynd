import { beforeEach, expect, it } from 'vitest'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import MemoryList from './MemoryList.vue'
import { useMemoriesStore } from '../../stores/memories.js'

let memories
beforeEach(() => {
  setActivePinia(createPinia())
  memories = useMemoriesStore()
  memories.all = [{ id: 'm1', title: 'One', tags: ['project:a'] }, { id: 'm2', title: 'Two', tags: [] }]
})

const ids = wrapper => wrapper.findAll('[data-memory-id]').map(c => c.attributes('data-memory-id'))
const toggles = wrapper => wrapper.findAll('button[aria-expanded]')

it('lists the memories the filters leave, and opens one', async () => {
  const wrapper = mount(MemoryList)
  expect(ids(wrapper)).toEqual(['m1', 'm2'])
  memories.projectFilter = 'a'
  await wrapper.vm.$nextTick()
  expect(ids(wrapper)).toEqual(['m1'])
  await wrapper.find('[data-memory-id="m1"]').trigger('click')
  expect(memories.selected.id).toBe('m1')
})

it('starts grouped by project, with counts', async () => {
  const wrapper = mount(MemoryList)
  const select = wrapper.find('label select')
  expect(wrapper.find('label').text()).toContain('Group by')
  expect(select.element.value).toBe('project')
  expect(wrapper.findAll('h2').map(h => h.findAll('button span:not([aria-hidden])').map(s => s.text()))).toEqual([['a', '1'], ['No project', '1']])
  await select.setValue('none')
  expect(wrapper.findAll('h2')).toHaveLength(0)
  expect(ids(wrapper)).toEqual(['m1', 'm2'])
})

it('collapses a group and keeps it collapsed when the list refreshes', async () => {
  const wrapper = mount(MemoryList, { attachTo: document.body })
  const card = () => wrapper.find('[data-memory-id="m1"]')
  await toggles(wrapper)[0].trigger('click')
  expect(toggles(wrapper)[0].attributes('aria-expanded')).toBe('false')
  expect(card().isVisible()).toBe(false)
  memories.all = memories.all.map(m => ({ ...m }))
  await wrapper.vm.$nextTick()
  expect(toggles(wrapper)[0].attributes('aria-expanded')).toBe('false')
  expect(card().isVisible()).toBe(false)
  // And when the list is left and shown again, but not under another grouping.
  wrapper.unmount()
  const again = mount(MemoryList, { attachTo: document.body })
  expect(toggles(again)[0].attributes('aria-expanded')).toBe('false')
  await again.find('select').setValue('layer')
  expect(toggles(again).map(t => t.attributes('aria-expanded'))).toEqual(['true'])
  again.unmount()
})

it('opens the group of the memory that gets opened, and not for a refresh', async () => {
  const wrapper = mount(MemoryList)
  await toggles(wrapper)[0].trigger('click')
  memories.select(memories.all[0])
  await wrapper.vm.$nextTick()
  expect(toggles(wrapper)[0].attributes('aria-expanded')).toBe('true')
  await toggles(wrapper)[0].trigger('click')
  memories.selected = { ...memories.all[0] }
  await wrapper.vm.$nextTick()
  expect(toggles(wrapper)[0].attributes('aria-expanded')).toBe('false')
})

it('says "No memories match your filter." with a Clear filters button', async () => {
  const wrapper = mount(MemoryList, { attachTo: document.body })
  memories.searchQuery = 'gone'
  await wrapper.vm.$nextTick()
  expect(wrapper.text()).toContain('No memories match your filter.')
  await wrapper.findAll('button').find(b => b.text() === 'Clear filters').trigger('click')
  expect(ids(wrapper)).toEqual(['m1', 'm2'])
  // The button is gone: focus must not fall to the page.
  expect(document.activeElement).toBe(wrapper.find('select').element)
  wrapper.unmount()
})

it('says there are no memories yet when there are none', async () => {
  memories.all = []
  const wrapper = mount(MemoryList)
  expect(wrapper.text()).toContain('No memories yet. Ask Claude to remember something.')
  expect(wrapper.text()).not.toContain('Clear filters')
})

it.each([
  ['moves within its group', all => [all[1], { ...all[0] }, all[2]]],
  ['moves to another group', all => [{ ...all[0], tags: ['project:b'] }, all[1], all[2]]],
])('a focused card keeps the focus when it %s', async (_, change) => {
  memories.all = ['m1', 'm2', 'm3'].map(id => ({ id, title: id, tags: ['project:a'] }))
  const wrapper = mount(MemoryList, { attachTo: document.body })
  wrapper.find('[data-memory-id="m1"]').element.focus()
  memories.all = change(memories.all)
  await new Promise(resolve => setTimeout(resolve))
  expect(document.activeElement.dataset.memoryId).toBe('m1')
  wrapper.unmount()
})

it('the focus stays in the list when the focused card goes away', async () => {
  const wrapper = mount(MemoryList, { attachTo: document.body })
  wrapper.find('[data-memory-id="m1"]').element.focus()
  memories.all = memories.all.slice(1)
  await new Promise(resolve => setTimeout(resolve))
  expect(document.activeElement).toBe(wrapper.find('select').element)
  wrapper.unmount()
})
