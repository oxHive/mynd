import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'

const api = vi.hoisted(() => ({ patchEdge: vi.fn() }))
vi.mock('../../api/edges.js', () => api)

import ConnectionList from './ConnectionList.vue'
import { useGraphStore } from '../../stores/graph.js'
import { useMemoriesStore } from '../../stores/memories.js'
import { useUiStore } from '../../stores/ui.js'

const edge = (id, source_id, target_id, extra = {}) =>
  ({ id, source_id, target_id, relationship: 'sibling', status: 'pending', link_text: null, ...extra })

let w, graph, memories, ui
function start(edges) {
  graph.edges = edges
  w = mount(ConnectionList, { props: { id: 'm1' }, attachTo: document.body })
}
beforeEach(() => {
  setActivePinia(createPinia())
  graph = useGraphStore()
  memories = useMemoriesStore()
  ui = useUiStore()
  memories.all = [['m1', 'One'], ['m2', 'Two'], ['m3', 'Three']].map(([id, title]) => ({ id, title, content: '', tags: [], layer: 'workspace' }))
  api.patchEdge.mockReset().mockResolvedValue({})
})
afterEach(() => w.unmount())
const button = name => w.find(`button[aria-label="${name}"]`)
const press = async b => { b.element.focus(); await b.trigger('click') }

it('opens a connected memory, one row each', async () => {
  start([edge('e1', 'm1', 'm2', { status: 'active' }), edge('e2', 'm2', 'm1', { status: 'active', relationship: 'child' })])
  expect(w.text()).toContain('Connections · 1')
  expect(w.text()).not.toContain('Suggested')
  const row = w.find('.conn-row')
  expect(row.text()).toMatch(/Two.*sibling.*parent/s)
  await row.trigger('click')
  expect(memories.selected.id).toBe('m2')
})

it('pointing at or focusing a row sets graph.pointedId, leaving clears it', async () => {
  start([edge('e1', 'm1', 'm2', { status: 'active' }), edge('e2', 'm3', 'm1')])
  for (const [li, id] of [[w.find('.conn-row').element.closest('li'), 'm2'], [button('Accept connection to Three').element.closest('li'), 'm3']]) {
    for (const [on, off] of [['mouseenter', 'mouseleave'], ['focusin', 'focusout']]) {
      li.dispatchEvent(new Event(on))
      expect(graph.pointedId).toBe(id)
      li.dispatchEvent(new Event(off))
      expect(graph.pointedId).toBeNull()
    }
  }
  // Its row goes away without the pointer leaving it.
  graph.pointedId = 'm2'
  graph.edges = [edge('e2', 'm3', 'm1')]
  await flushPromises()
  expect(graph.pointedId).toBeNull()
  graph.pointedId = 'm3'
  w.unmount()
  expect(graph.pointedId).toBeNull()
})

it('names Accept and Reject after the other memory', () => {
  start([edge('e1', 'm1', 'm2'), edge('e2', 'm3', 'm1')])
  expect(w.text()).toContain('Suggested connections · 2')
  for (const name of ['Two', 'Three']) {
    expect(button(`Accept connection to ${name}`).exists()).toBe(true)
    expect(button(`Reject connection to ${name}`).exists()).toBe(true)
  }
})

it('says what accepting does', () => {
  start([edge('e1', 'm1', 'm2', { link_text: 'two' })])
  expect(w.text()).toContain("Accepting adds a link to this memory's text.")
  w.unmount()
  start([edge('e1', 'm2', 'm1', { link_text: 'one' })])
  expect(w.text()).toContain('Accepting adds a link to the text of "Two".')
  w.unmount()
  start([edge('e1', 'm1', 'm2')])
  expect(w.text()).not.toContain('Accepting')
})

it('after Accept or Reject, focus goes to the next Accept, or out when none is left', async () => {
  start([edge('e1', 'm1', 'm2'), edge('e2', 'm1', 'm3')])
  await press(button('Accept connection to Two'))
  await flushPromises()
  expect(api.patchEdge).toHaveBeenCalledWith('e1', { status: 'active' })
  expect(ui.toast.message).toBe('Connection accepted')
  expect(w.find('.conn-row').text()).toContain('Two')
  expect(document.activeElement).toBe(button('Accept connection to Three').element)
  expect(w.emitted('done')).toBeUndefined()

  await press(button('Reject connection to Three'))
  await flushPromises()
  expect(api.patchEdge).toHaveBeenCalledWith('e2', { status: 'rejected' })
  expect(ui.toast.message).toBe('Suggestion rejected')
  expect(w.emitted('done')).toHaveLength(1)
})

it('disables both buttons while one is running, and keeps the card when it fails', async () => {
  let fail
  api.patchEdge.mockImplementation(() => new Promise((_, reject) => { fail = reject }))
  start([edge('e1', 'm1', 'm2'), edge('e2', 'm1', 'm3')])
  const accept = button('Accept connection to Two')
  await press(accept)
  expect(accept.element.disabled).toBe(true)
  expect(button('Reject connection to Two').element.disabled).toBe(true)
  expect(button('Accept connection to Three').element.disabled).toBe(false)
  accept.element.blur() // as browsers do; jsdom keeps the focus
  fail(new Error('500'))
  await flushPromises()
  expect(accept.element.disabled).toBe(false)
  expect(document.activeElement).toBe(accept.element)
  expect(ui.toast.message).toBe('Could not accept the suggestion')
})

it('the card of the same suggestion, seen from its other memory, does not keep the focus', async () => {
  start([edge('e1', 'm1', 'm2')])
  await press(w.findAll('button').find(b => b.text() === 'Two'))
  await w.setProps({ id: 'm2' })
  expect(w.text()).toContain('One')
  expect(document.activeElement).toBe(document.body) // MemoriesView then focuses the details
})

it('leaves the focus where the user moved it, and copes with being closed meanwhile', async () => {
  let done
  api.patchEdge.mockImplementation(() => new Promise(resolve => { done = resolve }))
  start([edge('e1', 'm1', 'm2'), edge('e2', 'm1', 'm3')])
  await press(button('Accept connection to Two'))
  const reject = button('Reject connection to Three').element
  reject.focus()
  done()
  await flushPromises()
  expect(document.activeElement).toBe(reject)

  await press(button('Accept connection to Three'))
  w.unmount()
  done()
  await flushPromises()
  expect(ui.toast.message).toBe('Connection accepted')
})
