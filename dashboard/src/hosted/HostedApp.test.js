import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'

vi.mock('../App.vue', () => ({ default: { template: '<div data-testid="demo"><slot name="notice" /></div>' } }))

import HostedApp from './HostedApp.vue'
import { useThemeStore } from '../stores/theme.js'
import { useUiStore } from '../stores/ui.js'
import { useTagSettingsStore } from '../stores/tagSettings.js'

window.matchMedia ??= () => ({ matches: false, addEventListener() {} })

let wrapper
// As with Back and Forward.
const goTo = async address => {
  history.replaceState(null, '', address)
  window.dispatchEvent(new PopStateEvent('popstate'))
  await flushPromises()
}
const address = () => location.pathname + location.hash
const start = () => (wrapper = mount(HostedApp, { attachTo: document.body }))
const button = name => wrapper.findAll('button').find(b => b.text().startsWith(name))
const inDemo = () => wrapper.find('[data-testid=demo]').exists()
const onSignIn = () => wrapper.find('h1').exists() && !inDemo()

beforeEach(() => {
  localStorage.clear()
  history.replaceState(null, '', '/')
  setActivePinia(createPinia())
})
afterEach(() => wrapper.unmount())

describe('HostedApp', () => {
  it.each(['/', '/#/', '/#/memories'])('opens on the sign-in page at "%s"', async address => {
    history.replaceState(null, '', address)
    start()
    expect(onSignIn()).toBe(true)
  })

  it.each(['/demo/', '/demo/#/memories'])('opens the demo at "%s"', link => {
    history.replaceState(null, '', link)
    start()
    expect(inDemo()).toBe(true)
    expect(address()).toBe(link)
  })

  it('opens Graph with Try the demo, and Back returns', async () => {
    start()
    await button('Try the demo').trigger('click')
    expect(address()).toBe('/demo/#/graph')
    expect(inDemo()).toBe(true)
    await goTo('/')
    expect(onSignIn()).toBe(true)
  })

  it("opens without what the landing page's embed saved meanwhile, but keeps its own view", async () => {
    start()
    localStorage.setItem('mynd.graph.camera', 'embed')
    await button('Try the demo').trigger('click')
    expect(localStorage.getItem('mynd.graph.camera')).toBe(null)
    localStorage.setItem('mynd.graph.camera', 'demo')
    await goTo('/')
    await button('Try the demo').trigger('click')
    expect(localStorage.getItem('mynd.graph.camera')).toBe('demo')
  })

  it('leaves with Exit demo, unless unsaved changes are kept', async () => {
    history.replaceState(null, '', '/demo/#/settings')
    start()
    const ui = useUiStore()
    ui.registerNavigationGuard(() => false)
    await button('Exit demo').trigger('click')
    expect(address()).toBe('/demo/#/settings')
    ui.registerNavigationGuard(() => true)
    await button('Exit demo').trigger('click')
    expect(address()).toBe('/')
    expect(onSignIn()).toBe(true)
  })

  it('forgets unsaved tag settings and the open view when left', async () => {
    history.replaceState(null, '', '/demo/#/settings')
    start()
    const ui = useUiStore(), tags = useTagSettingsStore()
    ui.activeView = 'settings'
    ui.memoriesView = 'list'
    tags.namespaces.mine = { color: '#000000' }
    expect(tags.isDirty).toBe(true)
    await goTo('/')
    expect(tags.isDirty).toBe(false)
    expect(ui.activeView).toBe('memories')
    expect(ui.memoriesView).toBe('graph')
    expect(onSignIn()).toBe(true)
  })

  it('clears what an earlier visit left, but keeps the theme', () => {
    const old = ['mynd.memories.drafts', 'mynd.graph.pinned', 'mynd.graph.camera']
    for (const key of [...old, 'mynd.theme']) localStorage.setItem(key, 'dark')
    start()
    expect(old.map(key => localStorage.getItem(key))).toEqual([null, null, null])
    expect(localStorage.getItem('mynd.theme')).toBe('dark')
  })

  it('says so after a reset, once', async () => {
    history.replaceState({ demoReset: true }, '', '/demo/#/memories')
    start()
    expect(useUiStore().toast).toEqual({ message: 'Sample data restored', visible: true })
    expect(history.state).toBe(null)
    expect(address()).toBe('/demo/#/memories')
  })

  it('is light on the sign-in page and follows the theme in the demo', async () => {
    localStorage.setItem('mynd.theme', 'dark')
    start()
    const theme = useThemeStore()
    expect(theme.resolved).toBe('light')
    await goTo('/demo/#/graph')
    expect(theme.resolved).toBe('dark')
    await goTo('/')
    expect(theme.resolved).toBe('light')
  })
})
