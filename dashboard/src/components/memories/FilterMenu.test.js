import { afterEach, beforeEach, expect, it } from 'vitest'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import FilterMenu from './FilterMenu.vue'
import { useMemoriesStore } from '../../stores/memories.js'
import { useUiStore } from '../../stores/ui.js'

let memories, outer, bubbled, w

const mem = (id, tags) => ({ id, title: id, content: '', tags, layer: 'workspace' })
const button = text => w.findAll('button').find(b => b.text() === text)
const clearButton = label => w.find(`button[aria-label="${label}"]`)
const box = tag => w.findAll('label').find(l => l.text().startsWith(tag)).find('input')
const match = () => w.find('[role="group"][aria-label="Match"]')
const openMenu = () => w.find('button[aria-expanded]').trigger('click')

beforeEach(() => {
  setActivePinia(createPinia())
  memories = useMemoriesStore()
  memories.all = [mem('a1', ['project:a', 'area:cli', 'rust']), mem('b1', ['project:b', 'area:web', 'rust']), mem('n1', ['go'])]
  outer = document.createElement('div')
  document.body.appendChild(outer)
  bubbled = 0
  outer.addEventListener('keydown', () => bubbled++)
  w = mount(FilterMenu, { attachTo: outer })
})
afterEach(() => {
  w.unmount()
  outer.remove()
})

it('offers every project with counts, and No project', async () => {
  await openMenu()
  const select = w.find('select')
  expect(select.findAll('option').map(o => o.text())).toEqual(['All projects (3)', 'a (1)', 'b (1)', 'No project (1)'])
  expect(document.activeElement).toBe(select.element)
  expect(select.element.selectedIndex).toBe(0)
  await select.setValue('a')
  expect(memories.projectFilter).toBe('a')
  await select.setValue('')
  expect(memories.projectFilter).toBe('')
  await select.findAll('option')[0].setSelected()
  expect(memories.projectFilter).toBeNull()
})

it('leaves project: tags out of the tag list and keeps ns:* rows', async () => {
  await openMenu()
  const rows = () => w.findAll('label:has(input[type="checkbox"])').map(l => l.text())
  expect(rows()).toEqual(['All tags', 'area:*any value2', 'area:cli1', 'area:web1', 'go1', 'rust2'])
  await w.find('input[aria-label="Search tags"]').setValue('cli')
  expect(rows()).toEqual(['area:cli1'])
  await w.find('input[aria-label="Search tags"]').setValue('nope')
  expect(w.text()).toContain('No tags match.')
})

it('picks several tags, and shows Match only from two', async () => {
  await openMenu()
  await box('go').setValue(true)
  expect(memories.tagFilters).toEqual(['go'])
  expect(match().exists()).toBe(false)
  await box('area:*').setValue(true)
  expect(memories.filtered.map(m => m.id)).toEqual(['a1', 'b1', 'n1'])
  const buttons = () => match().findAll('button').map(b => [b.text(), b.attributes('aria-pressed')])
  expect(buttons()).toEqual([['Any of them', 'true'], ['All of them', 'false']])
  await button('All of them').trigger('click')
  expect(buttons()).toEqual([['Any of them', 'false'], ['All of them', 'true']])
  expect(memories.filtered).toEqual([])
  await box('All tags').setValue(true)
  expect(memories.tagFilters).toEqual([])
})

it('All tags stays checked when clicked with no tag picked', async () => {
  await openMenu()
  await box('All tags').setValue(false)
  expect(box('All tags').element.checked).toBe(true)
})

it('shows each active filter with a labelled clear button', async () => {
  Object.assign(memories, { projectFilter: 'a', layerFilter: 'personal', tagFilters: ['rust', 'gone'] })
  await w.vm.$nextTick()
  for (const label of ['Clear project filter: a', 'Clear layer filter: Personal', 'Clear tag filter: rust', 'Clear tag filter: gone']) {
    await clearButton(label).trigger('click')
    expect(clearButton(label).exists()).toBe(false)
  }
  expect(memories.filtering).toBe(false)
  memories.projectFilter = ''
  await w.vm.$nextTick()
  expect(clearButton('Clear project filter: No project').exists()).toBe(true)
})

it('collapses three tags into "Any of 3 tags" / "All of 3 tags"', async () => {
  memories.tagFilters = ['rust', 'go', 'area:*']
  await w.vm.$nextTick()
  expect(w.text()).toContain('Any of 3 tags')
  memories.tagMatch = 'all'
  await w.vm.$nextTick()
  await clearButton('Clear tag filter: All of 3 tags').trigger('click')
  expect(memories.tagFilters).toEqual([])
})

it('keeps picked values that are no longer in use on offer', async () => {
  Object.assign(memories, { projectFilter: 'old', tagFilters: ['gone', 'was:*'] })
  await openMenu()
  expect(w.find('select').element.selectedOptions[0].text).toBe('old (0)')
  await box('gone').setValue(false)
  await box('was:*').setValue(false)
  expect(memories.tagFilters).toEqual([])
})

it('offers Org only when org sync is configured, and resets it when that goes away (MYND-014)', async () => {
  await openMenu()
  expect(button('Org')).toBeUndefined()
  useUiStore().orgInfo = { configured: true }
  await w.vm.$nextTick()
  await button('Org').trigger('click')
  expect(memories.layerFilter).toBe('org')
  expect(button('Org').attributes('aria-pressed')).toBe('true')
  useUiStore().orgInfo = null
  await w.vm.$nextTick()
  expect(memories.layerFilter).toBe('all')
})

it('Clear all clears the filters and keeps the search', async () => {
  await openMenu()
  expect(button('Clear all').attributes('disabled')).toBeDefined()
  Object.assign(memories, { projectFilter: 'a', tagFilters: ['rust', 'go'], tagMatch: 'all', searchQuery: 'x' })
  await w.vm.$nextTick()
  await button('Clear all').trigger('click')
  expect(memories.$state).toMatchObject({ projectFilter: null, tagFilters: [], tagMatch: 'any', searchQuery: 'x' })
})

// MemoriesView closes its details on an Escape that reaches it.
it('Escape closes the menu, focuses the button and stops there; when closed it bubbles', async () => {
  await openMenu()
  await w.find('select').trigger('keydown', { key: 'Escape' })
  const toggle = w.find('button[aria-expanded]')
  expect(toggle.attributes('aria-expanded')).toBe('false')
  expect(w.find('select').exists()).toBe(false)
  expect(document.activeElement).toBe(toggle.element)
  expect(bubbled).toBe(0)
  await toggle.trigger('keydown', { key: 'Escape' })
  expect(bubbled).toBe(1)
})

it('Done and a click outside close the menu', async () => {
  await openMenu()
  await button('Done').trigger('click')
  expect(w.find('select').exists()).toBe(false)
  await openMenu()
  document.body.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }))
  await w.vm.$nextTick()
  expect(w.find('select').exists()).toBe(false)
})

it('clearing a filter moves focus to the Filter button', async () => {
  memories.projectFilter = 'a'
  await w.vm.$nextTick()
  await clearButton('Clear project filter: a').trigger('click')
  expect(document.activeElement).toBe(w.find('button[aria-expanded]').element)
  expect(w.find('select').exists()).toBe(false)
})

it('unticking a tag no longer in use keeps focus in the menu, so Escape still closes it', async () => {
  memories.tagFilters = ['gone']
  await openMenu()
  box('gone').element.focus()
  await box('gone').setValue(false)
  await w.vm.$nextTick()
  expect(document.activeElement).toBe(w.find('input[aria-label="Search tags"]').element)
  await w.find('input[aria-label="Search tags"]').trigger('keydown', { key: 'Escape' })
  expect(w.find('select').exists()).toBe(false)
})

it('a tag box is named by its whole label, count included', async () => {
  await openMenu()
  for (const name of ['All tags', 'area:*']) expect(box(name).attributes('aria-label')).toBeUndefined()
  expect(box('area:*').element.labels[0].textContent).toMatch(/area:\*\s*any value\s*2/)
})
