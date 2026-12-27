import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import MemoriesToolbar from './MemoriesToolbar.vue'
import { useAuditStore } from '../../stores/audit.js'
import { useMemoriesStore } from '../../stores/memories.js'
import { useUiStore } from '../../stores/ui.js'

let w, memories, ui
const button = text => w.findAll('button').find(b => b.text().includes(text))
const search = () => w.find('input[aria-label="Search memories"]')
const status = () => w.find('[role="status"]').text()

beforeEach(() => {
  localStorage.clear()
  setActivePinia(createPinia())
  memories = useMemoriesStore()
  ui = useUiStore()
  memories.all = [
    { id: 'm1', title: 'One', content: 'mentions rust', tags: ['project:a'], layer: 'workspace' },
    { id: 'm2', title: 'Rust notes', content: '', tags: ['project:a', 'x'], layer: 'personal' },
    { id: 'm3', title: 'Three', content: 'rust again', tags: ['project:b', 'x'], layer: 'workspace' },
  ]
  w = mount(MemoriesToolbar, { attachTo: document.body, global: { stubs: { FilterMenu: true } } })
})
afterEach(() => w.unmount())

it('switches view with pressed buttons', async () => {
  const pressed = () => w.findAll('[role="group"][aria-label="Show memories as"] button').map(b => b.attributes('aria-pressed'))
  expect(pressed()).toEqual(['true', 'false', 'false'])
  await button('List').trigger('click')
  expect(ui.memoriesView).toBe('list')
  expect(pressed()).toEqual(['false', 'true', 'false'])
})

it('shows "3 memories", then "1 of 3" in a status while filtering', async () => {
  expect(status()).toBe('3 memories')
  memories.layerFilter = 'personal'
  await w.vm.$nextTick()
  expect(status()).toBe('1 of 3')
})

it('offers "2 more in other projects", which clears the project filter', async () => {
  memories.projectFilter = 'b'
  await search().setValue('rust')
  await button('2 more in other projects').trigger('click')
  expect(memories.projectFilter).toBe(null)
  expect(memories.searchQuery).toBe('rust')
  expect(button('in other projects')).toBeUndefined()
  expect(document.activeElement).toBe(search().element) // the button is gone
})

it('shows the search error', async () => {
  await search().setValue('tag:x &')
  expect(status()).toBe('Unfinished tag expression')
  await search().setValue('tag:x')
  expect(status()).toBe('2 of 3')
})

it('Enter opens the best match: a title match before a content match', async () => {
  await search().trigger('keydown', { key: 'Enter' })
  expect(memories.selected).toBe(null) // nothing searched for
  await search().setValue('rust')
  await search().trigger('keydown', { key: 'Enter' })
  expect(memories.selected.id).toBe('m2')
  await search().setValue('again')
  await search().trigger('keydown', { key: 'Enter' })
  expect(memories.selected.id).toBe('m3')
})

it('Enter opens nothing while composing, or while held down since an earlier press', async () => {
  await search().setValue('rust')
  await search().trigger('keydown', { key: 'Enter', isComposing: true })
  await search().trigger('keydown', { key: 'Enter', repeat: true })
  await search().trigger('keyup', { key: 'Enter' })
  expect(memories.selected).toBe(null)
})

it('Enter skips matches the layer or tag filter hides', async () => {
  memories.layerFilter = 'workspace'
  await search().setValue('rust')
  await search().trigger('keydown', { key: 'Enter' })
  expect(memories.selected.id).toBe('m1')
  memories.tagFilters = ['x']
  await search().trigger('keydown', { key: 'Enter' })
  expect(memories.selected.id).toBe('m3')
})

it('marks New with DRAFT when one is waiting', async () => {
  expect(button('New').text()).not.toContain('DRAFT')
  await button('New').trigger('click')
  expect(memories.creatingNew).toBe(true)
  memories.draft.title = 'half a thought'
  memories.select(null)
  await w.vm.$nextTick()
  expect(button('New').text()).toContain('DRAFT')
})

it('opens the audit panel', async () => {
  await button('audit').trigger('click')
  expect(useAuditStore().panelOpen).toBe(true)
})

it('/ focuses search, but only on this screen and outside fields and dialogs', async () => {
  const press = () => {
    document.activeElement.blur()
    const e = new KeyboardEvent('keydown', { key: '/', bubbles: true, cancelable: true })
    document.body.dispatchEvent(e)
    return e.defaultPrevented && document.activeElement === search().element
  }
  expect(press()).toBe(true)
  ui.activeView = 'settings'
  expect(press()).toBe(false)
  ui.activeView = 'memories'
  const dialog = document.createElement('div')
  dialog.setAttribute('role', 'dialog')
  document.body.append(dialog)
  expect(press()).toBe(false)
  dialog.remove()
})

it.each([
  ['a full local store', 1000, 5, true],
  ['a full org store', 5, 1000, true],
  ['two stores below the limit', 600, 600, false],
])('says that older memories are not searched, only while filtering: %s', async (_, local, org, cut) => {
  const some = (n, layer) => Array.from({ length: n }, (_, i) => ({ id: `${layer}${i}`, title: 'T', content: '', tags: [], layer }))
  memories.all = [...some(local - 1, 'workspace'), ...some(1, 'personal'), ...some(org, 'org')]
  await w.vm.$nextTick()
  expect(status()).not.toContain('newest')
  await search().setValue('tag:topic:backup')
  expect(status()).toContain(`0 of ${local + org}`)
  expect(status().includes('only the newest 1,000 searched')).toBe(cut)
})

it("in the landing page's embed, ends with a link to the full demo instead of audit and New (MYND-028)", async () => {
  expect(w.find('a').exists()).toBe(false)
  vi.stubGlobal('__HOSTED__', true)
  ui.embed = true
  w.unmount()
  w = mount(MemoriesToolbar, { attachTo: document.body, global: { stubs: { FilterMenu: true } } })
  expect(button('audit')).toBeUndefined()
  expect(button('New')).toBeUndefined()
  const link = w.get('a')
  expect(link.text()).toContain('Open the full demo')
  expect(link.attributes()).toMatchObject({ href: '/demo/#/graph', target: '_blank' })
  vi.unstubAllGlobals()
})
