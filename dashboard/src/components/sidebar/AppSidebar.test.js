import { describe, it, expect, beforeEach, afterEach } from 'vitest'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import AppSidebar from './AppSidebar.vue'
import { useUiStore } from '../../stores/ui.js'
import { useThemeStore } from '../../stores/theme.js'

// jsdom has no matchMedia; the theme store reads it for the System option.
window.matchMedia ??= () => ({ matches: false, addEventListener() {} })

describe('AppSidebar theme switcher', () => {
  beforeEach(() => {
    localStorage.clear()
    setActivePinia(createPinia())
  })
  // Don't leak the chosen theme into the other describe blocks.
  afterEach(() => {
    localStorage.clear()
    document.documentElement.removeAttribute('data-theme')
  })

  it('sets the shared theme mode and reflects changes made elsewhere', async () => {
    const wrapper = mount(AppSidebar)
    const radio = label => wrapper.find(`[role="radiogroup"][aria-label="Theme"] [aria-label="${label}"]`)
    expect(radio('System theme').attributes('aria-checked')).toBe('true')

    await radio('Dark theme').trigger('click')
    expect(useThemeStore().mode).toBe('dark')
    expect(radio('Dark theme').attributes('aria-checked')).toBe('true')
    expect(radio('System theme').attributes('aria-checked')).toBe('false')

    useThemeStore().setMode('light') // as Settings > Appearance does
    await wrapper.vm.$nextTick()
    expect(radio('Light theme').attributes('aria-checked')).toBe('true')
  })

  it('names the rail trigger after the current mode, and option labels add nothing to names (MYND-010)', async () => {
    const wrapper = mount(AppSidebar)
    const trigger = () => wrapper.get('button[aria-label^="Theme:"]')
    expect(trigger().attributes('aria-label')).toBe('Theme: System')
    useThemeStore().setMode('dark')
    await wrapper.vm.$nextTick()
    expect(trigger().attributes('aria-label')).toBe('Theme: Dark')
    const shorts = wrapper.findAll('[role="radio"] span[aria-hidden="true"]:not(.material-symbols-outlined)')
    expect(shorts.map(s => s.text())).toEqual(['System', 'Light', 'Dark'])
  })
})

describe('AppSidebar org status row', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('shows an org status row when org is configured', () => {
    const ui = useUiStore()
    ui.orgInfo = { configured: true, enabled: true, last_synced_at: null, conflict_count: 0 }
    const wrapper = mount(AppSidebar)
    expect(wrapper.text()).toContain('org')
  })

  it('does not show an org status row when org is not configured', () => {
    const ui = useUiStore()
    ui.orgInfo = null
    const wrapper = mount(AppSidebar)
    expect(wrapper.text()).not.toContain('org')
  })
})

describe('AppSidebar connection status', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
  })

  it('stays connected when only sync failed', () => {
    const ui = useUiStore()
    ui.serverStatus = 'sync_failed'
    const wrapper = mount(AppSidebar)
    expect(wrapper.text()).toContain('Connected')
    expect(wrapper.text()).not.toContain('Disconnected')
    expect(wrapper.text()).toContain('sync failed')
  })

  it('shows disconnected when the server is unreachable', () => {
    const ui = useUiStore()
    ui.serverStatus = 'unreachable'
    expect(mount(AppSidebar).text()).toContain('Disconnected')
  })

  it('warns when the last sync is older than 10 minutes', () => {
    const ui = useUiStore()
    ui.serverStatus = 'running'
    ui.syncInfo = { enabled: true, last_synced_at: Math.floor(Date.now() / 1000) - 20 * 60 }
    const label = mount(AppSidebar).find('.text-gold-dark')
    expect(label.exists()).toBe(true)
    expect(label.text()).toBe('synced 20m ago')
  })
})

describe('AppSidebar connection title (MYND-010)', () => {
  beforeEach(() => setActivePinia(createPinia()))
  const title = () => mount(AppSidebar).get('[title^="Connected"], [title^="Disconnected"]').attributes('title')

  it('names the address and when it last synced', () => {
    const ui = useUiStore()
    ui.serverStatus = 'running'
    ui.syncInfo = { enabled: true, last_synced_at: Math.floor(Date.now() / 1000) - 300 }
    expect(title()).toBe('Connected to localhost:3456, synced 5m ago')
  })

  it('says when sync failed or is off, and when the server is unreachable', () => {
    const ui = useUiStore()
    ui.serverStatus = 'sync_failed'
    expect(title()).toBe('Connected to localhost:3456, sync failed')
    ui.serverStatus = 'running'
    ui.syncInfo = null
    expect(title()).toBe('Connected to localhost:3456')
    ui.serverStatus = 'unreachable'
    expect(title()).toBe('Disconnected from localhost:3456')
  })
})
