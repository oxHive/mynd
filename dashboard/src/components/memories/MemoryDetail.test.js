import { afterEach, describe, it, expect, beforeEach, vi } from 'vitest'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'

const { getProjectTree, patchEdge } = vi.hoisted(() => ({ getProjectTree: vi.fn(), patchEdge: vi.fn(async () => ({})) }))
vi.mock('../../api/memories.js', async original => ({ ...await original(), getProjectTree }))
vi.mock('../../api/edges.js', () => ({ patchEdge }))

import MemoryDetail from './MemoryDetail.vue'
import { useGraphStore } from '../../stores/graph.js'
import { useMemoriesStore } from '../../stores/memories.js'
import { useUiStore } from '../../stores/ui.js'
import { useAuditStore } from '../../stores/audit.js'

describe('MemoryDetail org layer picker gating', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  function mountDetail() {
    return mount(MemoryDetail, {
      global: {
        stubs: {
          TagInput: true, MarkdownContent: true, DeleteConfirmModal: true,
          ConfirmModal: true, CopyIdButton: true, EmptyState: true,
        },
      },
    })
  }

  it('disables the org layer button when org is not configured', () => {
    const memories = useMemoriesStore()
    const ui = useUiStore()
    ui.orgInfo = null
    memories.startNew()
    const wrapper = mountDetail()
    const orgBtn = wrapper.findAll('button').find(b => b.text() === 'org')
    expect(orgBtn.attributes('disabled')).toBeDefined()
  })

  it('enables the org layer button when org is configured', () => {
    const memories = useMemoriesStore()
    const ui = useUiStore()
    ui.orgInfo = { configured: true, enabled: true, last_synced_at: null, conflict_count: 0, count: 0 }
    memories.startNew()
    const wrapper = mountDetail()
    const orgBtn = wrapper.findAll('button').find(b => b.text() === 'org')
    expect(orgBtn.attributes('disabled')).toBeUndefined()
  })

  it('every button in the bar has a name, the width button first and Close last (MYND-006)', () => {
    useMemoriesStore().select({ id: 'm1', title: 't', content: 'c', tags: [], layer: 'workspace' })
    const names = mountDetail().findAll('[data-testid="details-bar"] button').map(b => b.attributes('aria-label'))
    expect(names).toEqual(['Make details narrower', 'Download as Markdown', 'Flag for review', 'Delete memory', 'Close details'])
  })

  it('a new memory: Close keeps the draft, Cancel discards it', async () => {
    const memories = useMemoriesStore()
    memories.startNew()
    const wrapper = mountDetail()
    await wrapper.find('#mem-title').setValue('Idea')
    await wrapper.find('button[aria-label="Close and keep the draft"]').trigger('click')
    expect(wrapper.emitted('close')).toHaveLength(1)
    expect(memories.draft.title).toBe('Idea')
    await wrapper.findAll('button').find(b => b.text() === 'Cancel').trigger('click')
    expect(memories.creatingNew).toBe(false)
    expect(memories.hasNewDraft).toBe(false)
  })

  it('a failed save says so and keeps the edit', async () => {
    const memories = useMemoriesStore()
    const ui = useUiStore()
    memories.select({ id: 'm1', title: 't', content: 'c', tags: [], layer: 'workspace' })
    const wrapper = mountDetail()
    await wrapper.find('#mem-title').setValue('Edited')
    vi.spyOn(memories, 'save').mockRejectedValue(new Error('500'))
    await wrapper.findAll('button').find(b => b.text() === 'Save').trigger('click')
    await flushPromises()
    expect(ui.toast.message).toBe('Could not save the changes')
    expect(memories.draft.title).toBe('Edited')

    memories.startNew()
    Object.assign(memories.draft, { title: 'New', content: 'text' })
    await flushPromises()
    await wrapper.findAll('button').find(b => b.text() === 'Create').trigger('click')
    await flushPromises()
    expect(ui.toast.message).toBe('Could not create the memory')
    expect(memories.draft.title).toBe('New')
  })

  it('Ctrl+S saves only while the details are on screen', async () => {
    const memories = useMemoriesStore()
    const ui = useUiStore()
    const audit = useAuditStore()
    memories.select({ id: 'm1', title: 't', content: 'c', tags: [], layer: 'workspace' })
    const wrapper = mountDetail()
    await wrapper.find('#mem-title').setValue('Edited')
    const save = vi.spyOn(memories, 'save').mockResolvedValue(true)
    const press = () => window.dispatchEvent(new KeyboardEvent('keydown', { key: 's', ctrlKey: true, cancelable: true }))
    ui.activeView = 'settings'
    press()
    ui.activeView = 'memories'
    audit.panelOpen = true
    press()
    expect(save).not.toHaveBeenCalled()
    audit.panelOpen = false
    press()
    expect(save).toHaveBeenCalledTimes(1)
    wrapper.unmount()
  })
})

describe('MemoryDetail path, Back and connections', () => {
  let w, memories, ui, graph
  beforeEach(() => {
    localStorage.clear()
    setActivePinia(createPinia())
    getProjectTree.mockReset().mockResolvedValue({ root_id: 'r', nodes: [
      { id: 'r', title: 'root', homes: [], reachable: true, pointers: [{ target_id: 'k' }] },
      { id: 'k', title: 'Access keys', homes: [], reachable: true, pointers: [{ target_id: 'm1' }] },
      { id: 'm1', title: 'One', homes: [], reachable: true, pointers: [] },
    ] })
    memories = useMemoriesStore()
    ui = useUiStore()
    graph = useGraphStore()
    memories.all = [
      { id: 'm1', title: 'One', content: 'c', tags: ['project:wardn'], layer: 'personal' },
      { id: 'm2', title: 'Two', content: 'c', tags: [], layer: 'workspace' },
    ]
    memories.select(memories.all[0])
  })
  afterEach(() => w.unmount())
  const start = async (props = {}) => {
    w = mount(MemoryDetail, { props, attachTo: document.body, global: { stubs: { TagInput: true, MarkdownContent: true } } })
    await flushPromises()
  }
  const path = () => w.find('button[aria-label^="Show in the tree"]')
  const back = () => w.find('button[aria-label^="Back to "]:not([aria-label="Back to half and half"])')

  it('shows the path as project > indexes, and opens the tree there', async () => {
    memories.searchQuery = 'nothing has this'
    await start()
    expect(getProjectTree.mock.calls).toEqual([['wardn', 'workspace']])
    expect(path().attributes('aria-label')).toBe('Show in the tree: wardn, Access keys')
    await path().trigger('click')
    expect(ui.memoriesView).toBe('tree')
    expect(ui.treeTarget).toBe('m1')
    expect(memories.searchQuery).toBe('')
    expect(memories.selected.id).toBe('m1')
    expect(w.emitted('close')).toBeUndefined()
  })

  it('the path closes details that cover the tree', async () => {
    await start({ covering: true })
    await path().trigger('click')
    expect(w.emitted('close')).toHaveLength(1)
    expect(ui.treeTarget).toBe('m1')
  })

  it('shows the project alone when its tree fails, and no path without a project', async () => {
    getProjectTree.mockRejectedValue(new Error('no'))
    await start()
    expect(path().text()).toBe('wardn')
    memories.select(memories.all[1])
    await flushPromises()
    expect(path().exists()).toBe(false)
  })

  it('shows Back only when there is a previous memory, named after it', async () => {
    await start()
    expect(back().exists()).toBe(false)
    memories.select(memories.all[1])
    await flushPromises()
    expect(back().attributes('aria-label')).toBe('Back to One')
    await back().trigger('click')
    expect(memories.selected.id).toBe('m1')
    expect(back().exists()).toBe(false)
  })

  it('another memory starts at the top', async () => {
    await start()
    const body = w.find('[data-testid="details-body"]').element
    body.scrollTop = 80
    memories.select(memories.all[1])
    await flushPromises()
    expect(body.scrollTop).toBe(0)
  })

  it('focuses Close after the last suggestion', async () => {
    graph.edges = [{ id: 'e1', source_id: 'm1', target_id: 'm2', relationship: 'sibling', status: 'pending' }]
    await start()
    const reject = w.find('button[aria-label="Reject connection to Two"]')
    reject.element.focus()
    await reject.trigger('click')
    await flushPromises()
    expect(document.activeElement.getAttribute('aria-label')).toBe('Close details')
  })

  it('a title stays one line of text, however it wraps', async () => {
    await start()
    const title = w.find('#mem-title')
    await title.setValue('One\n two')
    expect(memories.draft.title).toBe('One two')
    await title.setValue('\nPasted line\n')
    expect(memories.draft.title).toBe('Pasted line')
    // Pasted in the middle: the caret stays after it.
    title.element.value = 'One\ntwo three'
    title.element.setSelectionRange(7, 7)
    await title.trigger('input')
    expect(memories.draft.title).toBe('One two three')
    expect(title.element.selectionStart).toBe(7)
    const enter = new KeyboardEvent('keydown', { key: 'Enter', cancelable: true })
    title.element.dispatchEvent(enter)
    expect(enter.defaultPrevented).toBe(true)
  })
})
