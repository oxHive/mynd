import { describe, it, expect, beforeEach } from 'vitest'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { nextTick } from 'vue'
import AppearanceSection from './AppearanceSection.vue'
import { useFontScaleStore } from '../../stores/fontScale.js'

// jsdom has no matchMedia; the theme store reads it for the System option.
window.matchMedia ??= () => ({ matches: false, addEventListener() {} })

const INPUT = '[aria-label="Base font size in pixels, 12 to 20"]'

describe('AppearanceSection base font size', () => {
  let wrapper, store
  const input = () => wrapper.find(INPUT)
  const button = label => wrapper.find(`button[aria-label="${label}"]`)
  const presets = () => wrapper.findAll('[role="group"][aria-label="Presets"] button')
  const preset = label => presets().find(b => b.text() === label)

  beforeEach(() => {
    localStorage.clear()
    setActivePinia(createPinia())
    wrapper = mount(AppearanceSection)
    store = useFontScaleStore()
  })

  it('shows the px stepper, presets and info, without the old slider', () => {
    expect(input().element.value).toBe('14')
    expect(button('Smaller, 1 px').exists()).toBe(true)
    expect(button('Larger, 1 px').exists()).toBe(true)
    expect(button('About Base font size').exists()).toBe(true)
    expect(presets().map(b => b.text())).toEqual(['Small 13', 'Default 14', 'Large 16', 'Larger 18'])
    expect(wrapper.text()).toContain('Default 14 px')
    expect(wrapper.find('input[type="range"]').exists()).toBe(false)
    expect(wrapper.text()).not.toContain('Text size')
    expect(wrapper.text()).not.toContain('%')
  })

  it('steps by 1 px and disables at the ends', async () => {
    await button('Larger, 1 px').trigger('click')
    expect(store.px).toBe(15)
    expect(input().element.value).toBe('15')
    store.setPx(20)
    await nextTick()
    expect(button('Larger, 1 px').attributes('disabled')).toBeDefined()
    store.setPx(12)
    await nextTick()
    expect(button('Smaller, 1 px').attributes('disabled')).toBeDefined()
  })

  it('commits typed input on Enter and on blur, clamped', async () => {
    await input().setValue('17')
    await input().trigger('keydown', { key: 'Enter' })
    expect(store.px).toBe(17)
    await input().setValue('25')
    await input().trigger('blur')
    expect(store.px).toBe(20)
    expect(input().element.value).toBe('20')
  })

  it('typing past the max at the max shows the max', async () => {
    store.setPx(20)
    await nextTick()
    await input().setValue('25')
    await input().trigger('keydown', { key: 'Enter' })
    expect(input().element.value).toBe('20')
  })

  it('invalid input falls back to the current value', async () => {
    await input().setValue('')
    await input().trigger('keydown', { key: 'Enter' })
    expect(store.px).toBe(14)
    expect(input().element.value).toBe('14')
  })

  it('presets set the size and show which one is active', async () => {
    await preset('Large 16').trigger('click')
    expect(store.px).toBe(16)
    expect(presets().map(b => b.attributes('aria-pressed'))).toEqual(['false', 'false', 'true', 'false'])
    store.setPx(15)
    await nextTick()
    expect(presets().every(b => b.attributes('aria-pressed') === 'false')).toBe(true)
  })
})
