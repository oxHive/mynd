import { describe, it, expect, beforeEach } from 'vitest'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import TagFilter from './TagFilter.vue'

describe('TagFilter clear (MYND-006)', () => {
  beforeEach(() => setActivePinia(createPinia()))

  it('clears from its own button without opening the menu, keeping focus', async () => {
    const w = mount(TagFilter, { props: { modelValue: 'topic:x' }, attachTo: document.body })
    const clear = w.find('button[aria-label="Clear tag filter"]')
    expect(clear.element.parentElement.closest('button')).toBe(null)
    await clear.trigger('click')
    expect(w.emitted('update:modelValue')).toEqual([['']])
    expect(w.find('.tag-filter-menu').exists()).toBe(false)
    expect(document.activeElement).toBe(w.find('button').element)
    w.unmount()
  })

  it('has no clear button when no filter is set', () => {
    expect(mount(TagFilter).find('button[aria-label="Clear tag filter"]').exists()).toBe(false)
  })
})
