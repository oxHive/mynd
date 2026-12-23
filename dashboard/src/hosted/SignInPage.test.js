import { afterEach, describe, expect, it } from 'vitest'
import { mount } from '@vue/test-utils'
import SignInPage from './SignInPage.vue'

let wrapper
const open = () => (wrapper = mount(SignInPage, { attachTo: document.body }))
const button = name => wrapper.findAll('button').find(b => b.text().replace(/\s+/g, ' ').startsWith(name))
afterEach(() => wrapper.unmount())

describe('SignInPage', () => {
  it('only lets people choose the demo', async () => {
    open()
    for (const name of ['Sign in with OxHive Coming soon', 'Use local Mynd Coming soon']) {
      expect(button(name).attributes('disabled'), name).toBeDefined()
    }
    await button('Try the demo').trigger('click')
    expect(wrapper.emitted('demo')).toHaveLength(1)
  })

  it('moves focus to its heading', () => {
    open()
    expect(document.activeElement.tagName).toBe('H1')
    expect(document.activeElement.textContent).toBe('Sign in to Mynd')
  })

  it('links to the install instructions in a new tab', () => {
    open()
    const link = wrapper.get('a')
    expect(link.text()).toBe('Install it')
    expect(link.attributes()).toMatchObject({
      href: 'https://github.com/oxHive/mynd#installation', target: '_blank', rel: 'noopener noreferrer',
    })
  })
})
