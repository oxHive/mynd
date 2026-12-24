import { describe, it, expect, beforeEach, vi } from 'vitest'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import MemoryDetail from './MemoryDetail.vue'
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
