import { describe, it, expect, beforeEach, afterEach } from 'vitest'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import AppSidebar from './AppSidebar.vue'
import { useUiStore } from '../../stores/ui.js'
import { useThemeStore } from '../../stores/theme.js'
import { useUpdateStore } from '../../stores/update.js'
import { useGraphStore } from '../../stores/graph.js'
import { useAuditStore } from '../../stores/audit.js'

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

describe('AppSidebar navigation', () => {
  it('has one Memories item with the suggestions badge, and no Graph item', () => {
    setActivePinia(createPinia())
    useGraphStore().edges = [{ id: 'e1', status: 'pending' }, { id: 'e2', status: 'active' }]
    useAuditStore().proposals = [{ id: 'p1' }]
    const items = mount(AppSidebar).findAll('nav button')
    expect(items.map(b => b.find('.nav__label').text())).toEqual(['Memories', 'Analytics', 'Feedback', 'Settings'])
    expect(items[0].find('.material-symbols-outlined').text()).toBe('graph_3')
    expect(items[0].text()).toMatch(/2$/)
    expect(items[0].attributes('aria-current')).toBe('page')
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
    expect(wrapper.text()).toContain('Org')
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

describe('AppSidebar org identity (MYND-014)', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    useUiStore().serverStatus = 'running'
  })
  const connected = () => ({
    configured: true, enabled: true, last_synced_at: Math.floor(Date.now() / 1000), conflict_count: 0,
    name: 'Northwind Labs', account: 'alex@northwind.dev', wardn: { connected: true },
  })

  it('shows initials, name and account, labelled for screen readers', () => {
    useUiStore().orgInfo = connected()
    const row = mount(AppSidebar).get('[data-testid="org-identity"]')
    expect(row.text()).toContain('NL')
    expect(row.text()).toContain('Northwind Labs')
    expect(row.text()).toContain('alex@northwind.dev')
    expect(row.attributes('title')).toBe('Northwind Labs, signed in with Wardn as alex@northwind.dev')
    expect(row.get('.sr-only').text()).toBe('Northwind Labs, signed in with Wardn as alex@northwind.dev')
    expect(row.element.tagName).toBe('DIV') // not interactive
  })

  it('no identity row on an older server', () => {
    useUiStore().orgInfo = { configured: true, enabled: true, last_synced_at: null, conflict_count: 0 }
    const w = mount(AppSidebar)
    expect(w.find('[data-testid="org-identity"]').exists()).toBe(false)
    expect(w.get('[data-testid="org-sync-line"]').text()).toBe('Org not yet synced')
    expect(w.find('[data-testid="org-sync-dot"]').exists()).toBe(false) // nothing synced yet, so no green
  })

  it('no identity row while Wardn is disconnected (left to MYND-015)', () => {
    useUiStore().orgInfo = { ...connected(), wardn: { connected: false } }
    expect(mount(AppSidebar).find('[data-testid="org-identity"]').exists()).toBe(false)
  })

  it('long names truncate', () => {
    useUiStore().orgInfo = connected()
    const row = mount(AppSidebar).get('[data-testid="org-identity"]')
    const texts = row.findAll('[aria-hidden="true"] span')
    expect(texts.length).toBe(2)
    expect(texts.every(s => s.classes().includes('truncate'))).toBe(true)
  })

  it('says Org synced with a green dot when active', () => {
    useUiStore().orgInfo = connected()
    const w = mount(AppSidebar)
    expect(w.get('[data-testid="org-sync-line"]').text()).toBe('Org synced just now')
    expect(w.get('[data-testid="org-sync-dot"]').classes()).toContain('bg-ok-dot')
  })

  it('the org ok dot has the same halo as the Connected dot (MYND-014 dot--ok)', () => {
    useUiStore().orgInfo = connected()
    const dot = mount(AppSidebar).get('[data-testid="org-sync-dot"]')
    expect(dot.classes()).toContain('shadow-[0_0_0_3px_rgba(95,184,122,0.18)]')
  })

  it('no ok dot while the server is unreachable', () => {
    useUiStore().orgInfo = connected()
    useUiStore().serverStatus = 'unreachable'
    expect(mount(AppSidebar).find('[data-testid="org-sync-dot"]').exists()).toBe(false)
  })

  it('sync disabled has no ok dot', () => {
    useUiStore().orgInfo = { ...connected(), enabled: false }
    const w = mount(AppSidebar)
    expect(w.get('[data-testid="org-sync-line"]').text()).toBe('Org sync disabled')
    expect(w.find('[data-testid="org-sync-dot"]').exists()).toBe(false)
  })

  it('stale org sync warns', () => {
    useUiStore().orgInfo = { ...connected(), last_synced_at: Math.floor(Date.now() / 1000) - 3600 }
    const w = mount(AppSidebar)
    expect(w.get('[data-testid="org-sync-line"]').classes()).toContain('text-gold-dark')
    expect(w.get('[data-testid="org-sync-dot"]').classes()).not.toContain('bg-ok-dot')
    expect(w.find('[data-testid="org-identity"]').exists()).toBe(true)
  })
})

describe('AppSidebar update card (MYND-019)', () => {
  beforeEach(() => setActivePinia(createPinia()))

  it('is a tinted, bordered card whose pill reacts to the row, and opens the dialog', async () => {
    const update = useUpdateStore()
    update.available = true
    update.latestVersion = '0.26.0'
    const row = mount(AppSidebar).findAll('button').find(b => b.text().includes('Update available'))
    expect(row.classes()).toEqual(expect.arrayContaining([
      'group', 'border', 'text-side-fg', 'hover:text-white', 'hover:border-gold-dark',
      'bg-[color-mix(in_srgb,var(--color-gold-dark)_18%,var(--color-side))]',
      'hover:bg-[color-mix(in_srgb,var(--color-gold-dark)_26%,var(--color-side))]',
      'border-[color-mix(in_srgb,var(--color-gold-dark)_60%,var(--color-side))]',
    ]))
    const pill = row.findAll('span').find(s => s.text() === 'v0.26.0')
    expect(pill.classes()).toEqual(expect.arrayContaining([
      'bg-gold-dark', 'transition-colors', 'duration-150',
      'group-hover:bg-[color-mix(in_srgb,var(--color-gold-dark)_70%,#fff)]',
      'group-focus-visible:bg-[color-mix(in_srgb,var(--color-gold-dark)_70%,#fff)]',
    ]))
    expect(pill.classes()).not.toContain('bg-gold')
    await row.trigger('click')
    expect(update.changelogOpen).toBe(true)
  })
})
