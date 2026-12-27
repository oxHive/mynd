// The embedded components as the hosted build shows them (MYND-020).
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'

window.matchMedia ??= () => ({ matches: false, addEventListener() {} })

const NOTE = 'Not available in the demo.'
let AppSidebar, ServerSection, SettingsView, ui, wrapper, writeText

beforeAll(async () => {
  vi.stubGlobal('__HOSTED__', true)
  vi.stubGlobal('fetch', () => { throw new Error('the demo must not send requests') })
  AppSidebar = (await import('../components/sidebar/AppSidebar.vue')).default
  ServerSection = (await import('../components/settings/ServerSection.vue')).default
  SettingsView = (await import('../views/SettingsView.vue')).default
})
afterAll(() => vi.unstubAllGlobals())

beforeEach(async () => {
  localStorage.clear()
  setActivePinia(createPinia())
  ui = (await import('../stores/ui.js')).useUiStore()
  await ui.pollServerStatus()
  writeText = vi.fn()
  Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true })
})
afterEach(() => { wrapper?.unmount(); wrapper = null })

it('sidebar says Demo, sample data', () => {
  wrapper = mount(AppSidebar)
  expect(wrapper.text()).toMatch(/Demo\s*sample data/)
  expect(wrapper.text()).not.toMatch(/Connected|localhost|127\.0\.0\.1/)
  expect(wrapper.text()).toMatch(new RegExp(`Memories\\s*${ui.serverInfo.memory_count}`))
  expect(wrapper.text()).toMatch(/Conflicts\s*1/)
})

it('settings summary describes the demo', () => {
  wrapper = mount(ServerSection)
  for (const part of [/Status\s*Demo/, /Storage\s*This page only/, /Agent\s*None/]) expect(wrapper.text()).toMatch(part)
  expect(wrapper.text()).not.toMatch(/Running|Up to date/)
})

describe('settings', () => {
  const open = async tab => {
    localStorage.setItem('mynd.settingsTab', tab)
    wrapper = mount(SettingsView)
    await flushPromises()
  }

  it.each(['server', 'sync', 'hive', 'integrations', 'agent', 'data'])('%s is locked', async tab => {
    await open(tab)
    expect(wrapper.text()).toContain(NOTE)
    const controls = wrapper.get('fieldset').findAll('button, input, select, textarea')
    expect(controls.length).toBeGreaterThan(0)
    expect(controls.filter(c => !c.element.matches(':disabled'))).toEqual([])
    expect(wrapper.findComponent({ name: 'SettingsRail' }).exists()).toBe(false)
  })

  it.each(['appearance', 'tags', 'limits', 'danger'])('%s works', async tab => {
    await open(tab)
    expect(wrapper.text()).not.toContain(NOTE)
    expect(wrapper.find('fieldset[disabled]').exists()).toBe(false)
  })
})

it('explains slash commands instead of copying them', async () => {
  await ui.copyToClipboard('/memory-edit mem_x')
  expect(writeText).not.toHaveBeenCalled()
  expect(ui.toast.message).toBe('With Mynd installed, this copies /memory-edit mem_x to paste into Claude Code')
  await ui.copyToClipboard('mem_x')
  expect(writeText).toHaveBeenCalledWith('mem_x')
  writeText.mockRejectedValueOnce(new Error('blocked'))
  await ui.copyToClipboard('mem_x')
  expect(ui.toast.message).toBe('Could not copy mem_x')
})
