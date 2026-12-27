import { describe, it, expect, beforeEach } from 'vitest'
import { mount, flushPromises } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import TagInput from './TagInput.vue'
import { useTagSettingsStore } from '../../stores/tagSettings.js'

// v-model wired back into props, so chips re-render the way MemoryDetail's do.
function mountInput(tags = []) {
  const w = mount(TagInput, {
    props: { modelValue: tags, 'onUpdate:modelValue': v => w.setProps({ modelValue: v }) },
    attachTo: document.body,
  })
  return w
}
const added = w => w.emitted('update:modelValue').at(-1)[0]

describe('TagInput suggestions from the keyboard', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    useTagSettingsStore().namespaces = { topic: { values: ['a11y', 'api'], values_mode: 'open' } }
  })

  it('arrows move the highlight with focus left in the field, and Enter adds it', async () => {
    const w = mountInput()
    const input = w.get('input[aria-label="Add tag"]')
    await input.setValue('topic:a')
    const options = w.findAll('[role="listbox"] [role="option"]')
    expect(options.map(o => o.text())).toEqual(['topic:a11y', 'topic:api'])
    expect(w.find('[role="listbox"] button').exists()).toBe(false)
    expect(input.attributes('aria-activedescendant')).toBeUndefined()

    await input.trigger('keydown', { key: 'ArrowUp' })
    expect(input.attributes('aria-activedescendant')).toBe(options[1].attributes('id'))
    await input.trigger('keydown', { key: 'ArrowDown' })
    expect(input.attributes('aria-activedescendant')).toBe(options[0].attributes('id'))
    expect(options[0].attributes('aria-selected')).toBe('true')

    await input.trigger('keydown', { key: 'Enter' })
    expect(added(w)).toEqual(['topic:a11y'])
    w.unmount()
  })

  it('Enter without arrowing adds the typed text, and Escape closes the list', async () => {
    const w = mountInput()
    const input = w.get('input[aria-label="Add tag"]')
    await input.setValue('topic:a')
    await input.trigger('keydown', { key: 'Escape' })
    expect(w.find('[role="listbox"]').exists()).toBe(false)
    expect(input.attributes('aria-expanded')).toBe('false')
    await input.trigger('keydown', { key: 'Enter' })
    expect(added(w)).toEqual(['topic:a'])
    w.unmount()
  })
})

describe('TagInput keeps keyboard focus', () => {
  beforeEach(() => setActivePinia(createPinia()))

  it('moves focus to the add field when a tag is removed', async () => {
    const w = mountInput(['topic:a11y', 'topic:api'])
    const remove = w.get('button[aria-label="Remove tag topic:a11y"]')
    remove.element.focus()
    await remove.trigger('click')
    await flushPromises()
    expect(added(w)).toEqual(['topic:api'])
    expect(document.activeElement).toBe(w.get('input[aria-label="Add tag"]').element)
    w.unmount()
  })

  it('keeps focus on a tag renamed from the keyboard', async () => {
    const w = mountInput(['topic:a11y'])
    await w.get('button[aria-label="Edit tag topic:a11y"]').trigger('click')
    await flushPromises()
    const edit = w.get('input[aria-label="Edit tag topic:a11y"]')
    await edit.setValue('topic:keyboard')
    await edit.trigger('keydown', { key: 'Enter' })
    await flushPromises()
    expect(added(w)).toEqual(['topic:keyboard'])
    expect(document.activeElement).toBe(w.get('button[aria-label="Edit tag topic:keyboard"]').element)
    w.unmount()
  })
})

describe('TagInput spaces around the colon', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    useTagSettingsStore().namespaces = { role: { values: ['root', 'index'], values_mode: 'fixed' } }
  })

  it.each([['Project : Demo', 'project:demo'], ['role: index', 'role:index']])('adds %j as %s', async (typed, tag) => {
    const w = mountInput()
    const input = w.get('input[aria-label="Add tag"]')
    await input.setValue(typed)
    await input.trigger('keydown', { key: 'Enter' })
    expect(added(w)).toEqual([tag])
    expect(w.text()).not.toContain('only allows')
    w.unmount()
  })

  it('suggests values after a space', async () => {
    const w = mountInput()
    await w.get('input[aria-label="Add tag"]').setValue('role: in')
    expect(w.findAll('[role="option"]').map(o => o.text())).toEqual(['role:index'])
    w.unmount()
  })
})
