import { describe, it, expect, beforeEach, vi } from 'vitest'
import { setActivePinia, createPinia } from 'pinia'
import { nextTick } from 'vue'
import { useFontScaleStore } from './fontScale.js'

const zoom = () => Number(document.documentElement.style.zoom)

// A fresh pinia means a fresh store, which re-reads storage.
function freshStore() {
  setActivePinia(createPinia())
  return useFontScaleStore()
}

describe('fontScale store', () => {
  beforeEach(() => {
    localStorage.clear()
    document.documentElement.style.zoom = ''
  })

  it('defaults to 14 px', () => {
    const store = freshStore()
    expect(store.px).toBe(14)
    expect(zoom()).toBe(1)
    expect(localStorage.getItem('mynd.baseFontPx')).toBe('14')
  })

  it('migrates an old percent once to the nearest px', () => {
    localStorage.setItem('mynd.fontScale', '115')
    const store = freshStore()
    expect(store.px).toBe(16)
    expect(localStorage.getItem('mynd.baseFontPx')).toBe('16')
    expect(localStorage.getItem('mynd.fontScale')).toBeNull()
  })

  it('clamps a migrated percent to 12-20', () => {
    localStorage.setItem('mynd.fontScale', '80')
    expect(freshStore().px).toBe(12)
    localStorage.clear()
    localStorage.setItem('mynd.fontScale', '200')
    expect(freshStore().px).toBe(20)
  })

  it('migrates the pre-rename hivemind.fontScale key', () => {
    localStorage.setItem('hivemind.fontScale', '100')
    expect(freshStore().px).toBe(14)
    expect(localStorage.getItem('hivemind.fontScale')).toBeNull()
    expect(localStorage.getItem('mynd.fontScale')).toBeNull()
  })

  it('prefers a stored px and still removes the old percent', () => {
    localStorage.setItem('mynd.baseFontPx', '18')
    localStorage.setItem('mynd.fontScale', '80')
    expect(freshStore().px).toBe(18)
    expect(localStorage.getItem('mynd.fontScale')).toBeNull()
  })

  it('ignores a garbage stored value', () => {
    localStorage.setItem('mynd.baseFontPx', 'abc')
    expect(freshStore().px).toBe(14)
    localStorage.clear()
    localStorage.setItem('mynd.baseFontPx', '0')
    expect(freshStore().px).toBe(14)
  })

  it('setPx clamps, rounds and ignores non-numbers', async () => {
    const store = freshStore()
    store.setPx(25)
    expect(store.px).toBe(20)
    store.setPx(11)
    expect(store.px).toBe(12)
    store.setPx(15.6)
    expect(store.px).toBe(16)
    store.setPx(NaN)
    expect(store.px).toBe(16)
    await nextTick()
    expect(localStorage.getItem('mynd.baseFontPx')).toBe('16')
    expect(zoom()).toBeCloseTo(16 / 14)
  })

  it('keeps working when storage writes throw', async () => {
    const blocked = () => { throw new Error('blocked') }
    const setItem = vi.spyOn(Storage.prototype, 'setItem').mockImplementation(blocked)
    const removeItem = vi.spyOn(Storage.prototype, 'removeItem').mockImplementation(blocked)
    try {
      const store = freshStore()
      expect(store.px).toBe(14)
      store.setPx(16)
      await nextTick()
      expect(zoom()).toBeCloseTo(16 / 14)
    } finally {
      setItem.mockRestore()
      removeItem.mockRestore()
    }
  })

  it('keeps the old percent when the px value cannot be saved', () => {
    localStorage.setItem('mynd.fontScale', '115')
    const setItem = vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => { throw new Error('full') })
    try {
      expect(freshStore().px).toBe(16)
    } finally {
      setItem.mockRestore()
    }
    expect(localStorage.getItem('mynd.fontScale')).toBe('115')
  })
})
