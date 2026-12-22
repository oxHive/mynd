import { describe, it, expect, beforeEach, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { useUpdateStore } from './update.js'
import { getUpdateState, applyUpdate } from '../api/update.js'

vi.mock('../api/update.js', () => ({ getUpdateState: vi.fn(), applyUpdate: vi.fn() }))

describe('update store', () => {
  beforeEach(() => {
    vi.resetAllMocks()
    setActivePinia(createPinia())
  })

  it('loads the release notes when an update is announced while the dashboard is open', async () => {
    getUpdateState.mockResolvedValue({ available: true, platform_supported: true, latest_version: '0.26.0', release_notes_md: '### Bug Fixes' })
    const update = useUpdateStore()
    update.handleEvent({ type: 'update_available', latest_version: '0.26.0' })
    await vi.waitFor(() => expect(update.releaseNotesMd).toBe('### Bug Fixes'))
  })

  it.each([
    [Object.assign(new Error('409 Conflict'), { detail: 'update already in progress' }), 'update already in progress'],
    [new TypeError('Failed to fetch'), 'Failed to fetch'],
  ])('a refused update ends in the failed state with the reason', async (err, message) => {
    applyUpdate.mockRejectedValue(err)
    const update = useUpdateStore()
    await update.startUpdate().catch(() => {})
    expect(update.status).toBe('failed')
    expect(update.error).toBe(message)
  })
})
