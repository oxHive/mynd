import { describe, it, expect, beforeEach, afterEach, vi } from 'vitest'
import { mount, enableAutoUnmount, flushPromises } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import UpdateModal from './UpdateModal.vue'
import { useUpdateStore } from '../../stores/update.js'
import { getUpdateState } from '../../api/update.js'
import { getStatus } from '../../api/memories.js'

vi.mock('../../api/update.js', () => ({ getUpdateState: vi.fn(), applyUpdate: vi.fn(async () => ({})) }))
vi.mock('../../api/memories.js', async original => ({ ...await original(), getStatus: vi.fn(async () => ({})) }))
enableAutoUnmount(afterEach)

const dialog = () => document.body.querySelector('[role="dialog"]')
const buttons = () => [...dialog().querySelectorAll('button')].map(b => b.textContent.trim())

async function open(state = {}) {
  getUpdateState.mockResolvedValue({
    available: true, platform_supported: true, current_version: '0.25.0', latest_version: '0.26.0',
    release_notes_md: '### Bug Fixes', ...state,
  })
  await useUpdateStore().refresh()
  const wrapper = mount(UpdateModal, { attachTo: document.body })
  await flushPromises()
  return wrapper
}

describe('UpdateModal (MYND-019)', () => {
  beforeEach(() => setActivePinia(createPinia()))

  it('available: a tall dialog with keyboard-scrollable notes, focus on the title', async () => {
    await open()
    expect(dialog().style.width).toBe('820px')
    expect(dialog().classList).toContain('p-7')
    expect(dialog().getAttribute('aria-label')).toBe('Update available: v0.26.0')
    expect(document.activeElement).toBe(dialog().querySelector('h3'))
    expect(dialog().textContent).toContain('Current version: v0.25.0')
    const notes = dialog().querySelector('[role="region"][aria-label="Release notes"]')
    expect(notes.getAttribute('tabindex')).toBe('0')
    expect(notes.textContent).toContain('Bug Fixes')
    expect(buttons()).toEqual(['Later', 'Update'])
  })

  it('manual install: shows the command instead of Update', async () => {
    await open({ upgrade_command: 'brew upgrade mynd' })
    expect(dialog().textContent).toContain('brew upgrade mynd')
    expect(buttons()).toEqual(['Copy', 'Close'])
  })

  it('failed: announces the reason and offers a retry', async () => {
    await open({ status: 'failed', error: 'checksum mismatch' })
    expect(dialog().querySelector('[role="alert"]').textContent).toContain('checksum mismatch')
    expect(buttons()).toEqual(['Later', 'Retry update'])
  })

  it('updating: small, without notes, takes focus and cannot be dismissed', async () => {
    const wrapper = await open()
    const dismiss = () => {
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
      dialog().parentElement.dispatchEvent(new MouseEvent('mousedown'))
    }
    dismiss()
    expect(wrapper.emitted('close')).toHaveLength(2)

    const update = [...dialog().querySelectorAll('button')].find(b => b.textContent.trim() === 'Update')
    update.focus()
    update.click()
    await flushPromises()
    expect(dialog().style.width).toBe('440px')
    expect(dialog().classList).not.toContain('p-7')
    expect(dialog().getAttribute('aria-label')).toBe('Updating to v0.26.0…')
    expect(dialog().querySelector('[role="region"]')).toBeNull()
    expect(document.activeElement).toBe(dialog().querySelector('h3'))
    dismiss()
    expect(wrapper.emitted('close')).toHaveLength(2)
  })

  it('closing returns focus to the control that opened it', async () => {
    const opener = document.body.appendChild(document.createElement('button'))
    opener.focus()
    const wrapper = await open()
    expect(document.activeElement).not.toBe(opener)
    wrapper.unmount()
    expect(document.activeElement).toBe(opener)
    opener.remove()
  })
  describe('progress', () => {
    beforeEach(() => vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval', 'Date'] }))
    afterEach(() => vi.useRealTimers())
    const now = () => Math.floor(Date.now() / 1000)

    it('tracks an update started in another window while it is open', async () => {
      await open()
      getStatus.mockClear()
      useUpdateStore().handleEvent({ type: 'update_progress', status: 'updating', started_at: now() })
      await flushPromises()
      await vi.advanceTimersByTimeAsync(5000)
      expect(dialog().textContent).toContain('Elapsed: 5s')
      expect(getStatus).toHaveBeenCalled()
      await vi.advanceTimersByTimeAsync(180_000)
      expect(buttons()).toEqual(['Reload page'])
    })

    it('stops polling once the update fails', async () => {
      await open({ status: 'updating', update_started_at: now() })
      useUpdateStore().handleEvent({ type: 'update_failed', error: 'x' })
      await flushPromises()
      getStatus.mockClear()
      await vi.advanceTimersByTimeAsync(10_000)
      expect(getStatus).not.toHaveBeenCalled()
    })

    it('a retry does not inherit the failed attempt\'s start time', async () => {
      await open({ status: 'failed', error: 'x', update_started_at: now() - 600 })
      ;[...dialog().querySelectorAll('button')].at(-1).click()
      await flushPromises()
      await vi.advanceTimersByTimeAsync(2000)
      expect(dialog().textContent).toContain('Elapsed: 0s')
    })
  })
})
