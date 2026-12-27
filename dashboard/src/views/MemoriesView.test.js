import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'

const api = vi.hoisted(() => ({
  countTokens: vi.fn(async () => ({ tokens: 1, max_content_tokens: 100 })),
  patchMemory: vi.fn(),
  deleteMemory: vi.fn(async () => null),
  getProjectTree: vi.fn(async () => ({ project: 'a', layer: 'workspace', root_id: null, nodes: [] })),
}))
vi.mock('../api/memories.js', () => api)

import MemoriesView from './MemoriesView.vue'
import { useAuditStore } from '../stores/audit.js'
import { useMemoriesStore } from '../stores/memories.js'
import { useUiStore } from '../stores/ui.js'

let w, memories, ui
const mounted = vi.fn()
const unmounted = vi.fn()
const canvasFocus = vi.fn()
const GraphCanvas = {
  name: 'GraphCanvas', template: '<canvas tabindex="0" />', mounted, unmounted,
  data: () => ({ panMode: false }),
  methods: { focus(id) { canvasFocus(id); this.$el.focus() } },
}

function start({ keepStores = false } = {}) {
  if (!keepStores) setActivePinia(createPinia())
  memories = useMemoriesStore()
  ui = useUiStore()
  memories.all = [
    { id: 'm2', title: 'Two', content: 'c', tags: ['project:z'], layer: 'personal', updated_at: 1 },
    { id: 'm1', title: 'One', content: 'c', tags: ['project:a'], layer: 'workspace', updated_at: 1 },
  ]
  w = mount(MemoriesView, { attachTo: document.body, global: { stubs: { GraphCanvas, PendingBar: true } } })
}
const details = () => w.find('[role="region"]')
const button = name => w.find(`button[aria-label="${name}"]`)
const show = view => { ui.memoriesView = view; return flushPromises() }
const open = async id => { memories.select(memories.all.find(m => m.id === id)); await flushPromises() }
const escape = async (at = document.activeElement) => {
  at.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
  await flushPromises()
}

beforeEach(() => { localStorage.clear(); vi.clearAllMocks(); start() })
afterEach(() => { w.unmount(); vi.unstubAllGlobals() })

it('keeps the canvas mounted in List and Tree', async () => {
  for (const view of ['list', 'tree']) {
    await show(view)
    expect(w.find('canvas').isVisible()).toBe(false)
  }
  expect(w.findAll('h2').map(h => h.text())).toEqual([expect.stringContaining('a'), expect.stringContaining('z')]) // both at once
  await show('graph')
  expect(w.find('canvas').isVisible()).toBe(true)
  expect(mounted).toHaveBeenCalledTimes(1)
  expect(unmounted).not.toHaveBeenCalled()
})

it('shows the details only while a memory is open or a new one is written', async () => {
  expect(details().isVisible()).toBe(false)
  await open('m1')
  expect(details().isVisible()).toBe(true)
  memories.startNew()
  await flushPromises()
  expect(details().isVisible()).toBe(true)
  expect(document.activeElement.id).toBe('mem-title')
  memories.cancelNew()
  await flushPromises()
  expect(details().isVisible()).toBe(false)
})

it('cancelling a new memory in Tree, with none open before, focuses the view switch', async () => {
  await show('tree')
  memories.startNew()
  await flushPromises()
  const cancel = w.findAll('button').find(b => b.text() === 'Cancel')
  cancel.element.focus()
  await cancel.trigger('click')
  await flushPromises()
  expect(document.activeElement.tagName).toBe('BUTTON') // not <body>
  expect(document.activeElement.textContent).toContain('Tree')
})

it('hides the details while the audit panel is open and keeps the draft', async () => {
  await open('m1')
  await w.find('#mem-title').setValue('Edited')
  useAuditStore().openPanel()
  await flushPromises()
  expect(details().isVisible()).toBe(false)
  await escape(document.body) // must not close what nobody sees
  useAuditStore().closePanel()
  await flushPromises()
  expect(details().isVisible()).toBe(true)
  expect(w.find('#mem-title').element.value).toBe('Edited')
})

it('remembers the details width', async () => {
  expect(ui.detailsWide).toBe(true)
  await open('m1')
  await button('Make details narrower').trigger('click')
  expect(button('Back to half and half').exists()).toBe(true)
  expect(localStorage.getItem('mynd.details.width')).toBe('narrow')
  w.unmount()
  start()
  expect(ui.detailsWide).toBe(false)
  await open('m1')
  await button('Back to half and half').trigger('click')
  expect(localStorage.getItem('mynd.details.width')).toBe('half')
})

it('the conflict banner shows in every left view', async () => {
  await open('m1')
  memories.draft.title = 'Mine'
  memories.conflict = { ...memories.selected, title: 'Theirs' }
  for (const view of ['graph', 'list', 'tree']) {
    await show(view)
    expect(details().isVisible()).toBe(true)
    expect(details().text()).toContain('This memory was updated elsewhere')
  }
})

it('closing hands focus to the memory, or to the view button when it is not shown', async () => {
  const close = async () => { button('Close details').element.focus(); await button('Close details').trigger('click'); await flushPromises() }
  const viewButton = () => w.find('[aria-label="Show memories as"] [aria-pressed="true"]').element
  await open('m1')
  await close()
  expect(canvasFocus).toHaveBeenCalledWith('m1')
  expect(document.activeElement.tagName).toBe('CANVAS')

  await show('list')
  await open('m1')
  await close()
  expect(document.activeElement.dataset.memoryId).toBe('m1')

  memories.layerFilter = 'personal'
  for (const view of ['list', 'graph']) {
    await show(view)
    await open('m1')
    await close()
    expect(document.activeElement).toBe(viewButton())
  }
})

it('closing in Tree hands focus to the row, also under a folded index', async () => {
  const node = (id, points = []) => ({ id, title: id, homes: [], reachable: true, pointers: points.map(target_id => ({ target_id, text: '' })) })
  memories.all.push(...['r', 'i'].map(id => ({ id, title: id, content: 'c', tags: ['project:a'], layer: 'workspace', updated_at: 1 })))
  api.getProjectTree.mockImplementation(async project => (project === 'a'
    ? { root_id: 'r', nodes: [node('r', ['i']), node('i', ['m1']), node('m1')] }
    : { root_id: null, nodes: [] }))
  await show('tree')
  await open('m1')
  await button('Fold i').trigger('click')
  expect(w.find('[data-memory-id="m1"]').exists()).toBe(false)
  button('Close details').element.focus()
  await button('Close details').trigger('click')
  await flushPromises()
  expect(document.activeElement.dataset.memoryId).toBe('m1')
})

it('"Show in the list" lands on the memories without a project, also with a memory open', async () => {
  memories.all.push({ id: 'p', title: 'Loose', content: 'c', tags: [], layer: 'personal', updated_at: 1 })
  ui.listGroupBy = 'layer'
  ui.listCollapsed.add('project:')
  await open('m1')
  await show('tree')
  await w.findAll('button').find(b => b.text() === 'Show in the list').trigger('click')
  await flushPromises()
  expect(document.activeElement.textContent).toContain('No project')
  expect(document.activeElement.getAttribute('aria-expanded')).toBe('true')
  expect(ui.listTarget).toBeNull()
})

it('deleting the open memory leaves focus on the view button', async () => {
  await open('m1')
  button('Delete memory').element.focus()
  await button('Delete memory').trigger('click')
  await flushPromises()
  ;[...document.querySelectorAll('[role="dialog"] button')].find(b => b.textContent.trim() === 'Delete').click()
  await flushPromises()
  expect(memories.all.map(m => m.id)).toEqual(['m2'])
  expect(document.activeElement).toBe(w.find('[aria-label="Show memories as"] [aria-pressed="true"]').element)
})

it('Escape leaves pan mode first, but only where the graph shows', async () => {
  const canvas = w.findComponent({ name: 'GraphCanvas' })
  canvas.vm.panMode = true
  await open('m1')
  await escape(document.body)
  expect(memories.selected.id).toBe('m1')
  await show('list') // pan mode can't be left from here
  await escape(document.body)
  expect(memories.selected).toBe(null)
})

it('Escape in a field, a dialog or another view keeps the details', async () => {
  await open('m1')
  await escape(w.find('#mem-title').element)
  await button('Delete memory').trigger('click')
  await flushPromises()
  await escape(document.body)
  await flushPromises()
  expect(document.querySelector('[role="dialog"]')).toBe(null)
  ui.activeView = 'settings'
  await escape(document.body)
  expect(memories.selected.id).toBe('m1')
})

it('in a narrow window the covered side is inert, and focus moves with the details', async () => {
  w.unmount()
  vi.stubGlobal('matchMedia', () => ({ matches: true, addEventListener() {}, removeEventListener() {} }))
  start()
  await show('list')
  // jsdom has no inert property, so Vue writes the attribute as text.
  const inert = () => w.find('[data-testid="left"]').attributes('inert')
  const card = () => w.find('[data-memory-id="m1"]')
  expect(inert()).toBe('false')
  card().element.focus()
  await card().trigger('click')
  await flushPromises()
  expect(inert()).toBe('true')
  expect(document.activeElement).toBe(w.find('[data-testid="details-body"]').element)
  useAuditStore().openPanel()
  await flushPromises()
  expect(inert()).toBe('false')
  expect(document.activeElement).toBe(card().element)
  useAuditStore().closePanel()
  await flushPromises()
  expect(document.activeElement).toBe(w.find('[data-testid="details-body"]').element)
  await escape()
  expect(inert()).toBe('false')
  expect(document.activeElement).toBe(card().element)
})

it('the flag button says whether its menu is open, and hiding the details closes it', async () => {
  await open('m1')
  const flag = button('Flag for review')
  expect(flag.attributes('aria-expanded')).toBe('false')
  await flag.trigger('click')
  expect(flag.attributes('aria-expanded')).toBe('true')
  useAuditStore().openPanel()
  await flushPromises()
  expect(flag.attributes('aria-expanded')).toBe('false')
})

it.each(['select', 'reveal', 'goBack', 'startNew'])('%s closes the audit panel', async how => {
  await open('m1')
  await open('m2')
  const audit = useAuditStore()
  audit.openPanel()
  const m2 = memories.all.find(m => m.id === 'm2') // the one already open
  memories[how](...{ select: [m2], reveal: ['m2'] }[how] ?? [])
  expect(audit.panelOpen).toBe(false)
})

it('closing a memory, or choosing again during a conflict, treats the audit panel right', async () => {
  const audit = useAuditStore()
  await open('m1')
  audit.openPanel()
  memories.select(null)
  expect(audit.panelOpen).toBe(true)
  audit.closePanel()
  await open('m1')
  memories.draft.title = 'Mine'
  memories.conflict = { ...memories.selected, title: 'Theirs' }
  audit.openPanel()
  await open('m1')
  expect(audit.panelOpen).toBe(false)
  expect(memories.conflict.title).toBe('Theirs')
})

// The landing page's embed (MYND-028)
const startEmbed = ({ narrow = false } = {}) => {
  w.unmount()
  vi.stubGlobal('__HOSTED__', true)
  vi.stubGlobal('matchMedia', () => ({ matches: narrow, addEventListener() {}, removeEventListener() {} }))
  setActivePinia(createPinia())
  useUiStore().embed = true
  start({ keepStores: true })
}
const peek = () => w.find('[data-testid="show-details"]')
const hide = async () => { button('Hide details').element.focus(); await button('Hide details').trigger('click'); await flushPromises() }

it('only the embed can hide the details', async () => {
  await open('m1')
  expect(button('Hide details').exists()).toBe(false)
})

it('hiding the details keeps the memory open, and focus follows the button that shows', async () => {
  startEmbed()
  await open('m1')
  expect(peek().exists()).toBe(false)
  await hide()
  expect(details().isVisible()).toBe(false)
  expect(memories.selected.id).toBe('m1')
  expect(peek().text()).toContain('One')
  expect(document.activeElement).toBe(peek().element)
  await open('m2')
  expect(details().isVisible()).toBe(false)
  expect(peek().text()).toContain('Two')
  await peek().trigger('click')
  await flushPromises()
  expect(details().isVisible()).toBe(true)
  expect(peek().exists()).toBe(false)
  expect(document.activeElement).toBe(button('Hide details').element)
})

it('Escape with hidden details closes the memory, and the next one shows its details', async () => {
  startEmbed()
  await open('m1')
  await hide()
  await escape()
  expect(memories.selected).toBe(null)
  expect(peek().exists()).toBe(false)
  expect(document.activeElement.tagName).toBe('CANVAS')
  await open('m2')
  expect(details().isVisible()).toBe(true)
})

it('Review next shows hidden details, where Accept and Reject are', async () => {
  startEmbed()
  await open('m1')
  await hide()
  w.findComponent({ name: 'PendingBar' }).vm.$emit('next')
  await flushPromises()
  expect(details().isVisible()).toBe(true)
})

it('where the details would cover the graph, the embed starts with them hidden', async () => {
  startEmbed({ narrow: true })
  await open('m1')
  expect(details().isVisible()).toBe(false)
  expect(peek().exists()).toBe(true)
  expect(w.find('[data-testid="left"]').attributes('inert')).toBe('false')
})
