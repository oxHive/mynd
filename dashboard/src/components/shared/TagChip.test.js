import { describe, it, expect, beforeEach } from 'vitest'
import { mount, flushPromises } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import TagChip from './TagChip.vue'

describe('TagChip remove (MYND-006)', () => {
  beforeEach(() => setActivePinia(createPinia()))

  it('names the remove button after its tag and emits remove', async () => {
    const w = mount(TagChip, { props: { tag: 'project:mynd', removable: true } })
    const btn = w.find('button')
    expect(btn.attributes('aria-label')).toBe('Remove tag project:mynd')
    expect(btn.attributes('type')).toBe('button')
    await btn.trigger('click')
    expect(w.emitted('remove')).toHaveLength(1)
  })
})

describe('TagChip edit from the keyboard', () => {
  beforeEach(() => setActivePinia(createPinia()))

  it('starts editing from the tag button and puts focus back on Escape', async () => {
    const w = mount(TagChip, { props: { tag: 'topic:a11y', editable: true }, attachTo: document.body })
    await w.get('button[aria-label="Edit tag topic:a11y"]').trigger('click')
    await flushPromises()
    const input = w.get('input')
    expect(document.activeElement).toBe(input.element)
    await input.trigger('keydown', { key: 'Escape' })
    await flushPromises()
    expect(document.activeElement).toBe(w.get('button[aria-label="Edit tag topic:a11y"]').element)
    w.unmount()
  })

  it('sees no change in a space after the colon', async () => {
    const w = mount(TagChip, { props: { tag: 'project:demo', editable: true } })
    await w.get('button[aria-label="Edit tag project:demo"]').trigger('click')
    await flushPromises()
    await w.get('input').setValue('project: demo')
    await w.get('input').trigger('keydown', { key: 'Enter' })
    expect(w.emitted('edit')).toBeUndefined()
  })

  it('has no edit button when not editable', () => {
    const w = mount(TagChip, { props: { tag: 'topic:a11y' } })
    expect(w.find('button').exists()).toBe(false)
  })
})
