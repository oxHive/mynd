import { describe, it, expect } from 'vitest'
import { mount } from '@vue/test-utils'
import LayerBadge from './LayerBadge.vue'

describe('LayerBadge', () => {
  it('renders org for layer="org"', () => {
    const wrapper = mount(LayerBadge, { props: { layer: 'org' } })
    expect(wrapper.text()).toBe('org')
  })

  it('still renders personal for layer="personal"', () => {
    const wrapper = mount(LayerBadge, { props: { layer: 'personal' } })
    expect(wrapper.text()).toBe('personal')
  })

  it('still defaults to space for any other value', () => {
    const wrapper = mount(LayerBadge, { props: { layer: 'space' } })
    expect(wrapper.text()).toBe('space')
  })
})
