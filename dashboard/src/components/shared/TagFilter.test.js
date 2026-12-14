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

describe('TagFilter escape', () => {
  beforeEach(() => setActivePinia(createPinia()))

  // GraphView closes the detail panel on an Escape that bubbles to its root, so an
  // Escape that closes this menu must stop here; once it's closed, Escape bubbles.
  it('closes the open menu, returns focus to its button and stops there', async () => {
    const outer = document.createElement('div')
    document.body.appendChild(outer)
    let bubbled = 0
    outer.addEventListener('keydown', () => bubbled++)
    const w = mount(TagFilter, { attachTo: outer })
    const toggle = w.find('button')
    await toggle.trigger('click')
    await w.find('.tag-filter-menu input').trigger('keydown', { key: 'Escape' })
    expect(w.find('.tag-filter-menu').exists()).toBe(false)
    expect(document.activeElement).toBe(toggle.element)
    expect(bubbled).toBe(0)
    await toggle.trigger('keydown', { key: 'Escape' })
    expect(bubbled).toBe(1)
    w.unmount()
    outer.remove()
  })
})
