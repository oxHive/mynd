import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'

vi.mock('../views/MemoriesView.vue', () => ({ default: { template: '<div data-testid="memories" />' } }))

import EmbedApp from './EmbedApp.vue'
import { useAuditStore } from '../stores/audit.js'
import { useGraphStore } from '../stores/graph.js'
import { useMemoriesStore } from '../stores/memories.js'
import { useThemeStore } from '../stores/theme.js'
import { useUiStore } from '../stores/ui.js'

window.matchMedia ??= () => ({ matches: false, addEventListener() {} })

let wrapper
async function start(address = '/demo/embed/') {
  history.replaceState(null, '', address)
  wrapper = mount(EmbedApp)
  await vi.waitFor(() => expect(wrapper.find('[data-testid=memories]').exists()).toBe(true))
}

beforeEach(() => { vi.stubGlobal('__HOSTED__', true); localStorage.clear(); setActivePinia(createPinia()) })
afterEach(() => { wrapper.unmount(); vi.unstubAllGlobals() })

it('opens on the graph with one memory open and room beside its details', async () => {
  await start()
  const ui = useUiStore()
  expect(useMemoriesStore().selected.title).toBe('Prices are integers in cents')
  expect(ui.embed).toBe(true)
  expect(ui.memoriesView).toBe('graph')
  expect(ui.detailsWide).toBe(false)
})

it('has the connection suggestions but no audit fixes, which it could not show', async () => {
  await start()
  expect(useGraphStore().pendingEdges.length).toBeGreaterThan(0)
  expect(useAuditStore().proposals).toEqual([])
})

it.each([['', 'light'], ['?theme=light', 'light'], ['?theme=dark', 'dark'], ['?theme=blue', 'light']])('"%s" shows %s, whatever the visitor saved', async (query, shown) => {
  localStorage.setItem('mynd.theme', shown === 'dark' ? 'light' : 'dark')
  await start('/demo/embed/' + query)
  expect(useThemeStore().resolved).toBe(shown)
  expect(document.documentElement.dataset.theme).toBe(shown)
})

it('says so when the demo could not load', async () => {
  vi.spyOn(useMemoriesStore(), 'fetchAll').mockRejectedValue(new Error('offline'))
  wrapper = mount(EmbedApp)
  await vi.waitFor(() => expect(wrapper.get('[role=alert]').text()).toContain('could not load'))
  expect(wrapper.find('[data-testid=memories]').exists()).toBe(false)
})

it("doesn't touch the saved theme and details width, and starts without old drafts", async () => {
  localStorage.setItem('mynd.theme', 'dark')
  localStorage.setItem('mynd.details.width', 'half')
  localStorage.setItem('mynd.memories.drafts', '{"x":{}}')
  await start()
  useUiStore().detailsWide = true
  useUiStore().detailsWide = false
  await flushPromises()
  expect(localStorage.getItem('mynd.theme')).toBe('dark')
  expect(localStorage.getItem('mynd.details.width')).toBe('half')
  expect(localStorage.getItem('mynd.memories.drafts') ?? '{}').toBe('{}')
})
