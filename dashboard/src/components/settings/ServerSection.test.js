import { describe, it, expect, beforeEach } from 'vitest'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import ServerSection from './ServerSection.vue'
import { useUpdateStore } from '../../stores/update.js'

const GOLD = 'text-[color-mix(in_srgb,var(--gold)_70%,var(--fg-strong))]'

describe('ServerSection version cell (MYND-019)', () => {
  beforeEach(() => setActivePinia(createPinia()))

  it.each([
    ['idle', 'v0.26.0 available', GOLD],
    ['failed', 'Update failed', 'text-danger'],
  ])('%s: a button that opens the dialog and underlines only its text', async (status, text, color) => {
    const update = useUpdateStore()
    Object.assign(update, { available: true, platformSupported: true, latestVersion: '0.26.0', status })
    const wrapper = mount(ServerSection)
    expect(wrapper.find('button').exists()).toBe(true)
    const button = wrapper.get('button')
    expect(button.classes()).toEqual(expect.arrayContaining(['group', color]))
    expect(button.classes()).not.toContain('hover:underline')
    const label = button.findAll('span').find(s => s.text() === text)
    expect(label.classes()).toContain('group-hover:underline')
    await button.trigger('click')
    expect(update.changelogOpen).toBe(true)
  })

  it('has no button while updating, when up to date, or where the platform cannot update', async () => {
    const update = useUpdateStore()
    const w = mount(ServerSection)
    expect(w.text()).toContain('Up to date')
    expect(w.find('button').exists()).toBe(false)
    Object.assign(update, { available: true, latestVersion: '0.26.0', platformSupported: false })
    await w.vm.$nextTick()
    expect(w.text()).toContain('v0.26.0 available')
    expect(w.find('button').exists()).toBe(false)
    update.status = 'updating'
    await w.vm.$nextTick()
    expect(w.text()).toContain('Updating…')
    expect(w.find('button').exists()).toBe(false)
  })
})
