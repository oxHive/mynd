import { describe, it, expect } from 'vitest'
import { mount } from '@vue/test-utils'
import { defineComponent, h } from 'vue'
import InfoTip from './InfoTip.vue'

describe('InfoTip', () => {
  it('wires the button to the tooltip', () => {
    const wrapper = mount(InfoTip, { props: { label: 'Base font size', text: 'Hello' } })
    const button = wrapper.find('button')
    const tip = wrapper.find('[role="tooltip"]')
    expect(button.attributes('aria-label')).toBe('About Base font size')
    expect(tip.text()).toBe('Hello')
    expect(tip.attributes('id')).toBeTruthy()
    expect(button.attributes('aria-describedby')).toBe(tip.attributes('id'))
  })

  it('gives each instance its own id', () => {
    const Two = defineComponent({
      render: () => [h(InfoTip, { label: 'A', text: 'a' }), h(InfoTip, { label: 'B', text: 'b' })],
    })
    const wrapper = mount(Two)
    const buttons = wrapper.findAll('button')
    const tips = wrapper.findAll('[role="tooltip"]')
    expect(tips[0].attributes('id')).not.toBe(tips[1].attributes('id'))
    expect(buttons[0].attributes('aria-describedby')).toBe(tips[0].attributes('id'))
    expect(buttons[1].attributes('aria-describedby')).toBe(tips[1].attributes('id'))
  })

  it('Escape blurs the button', async () => {
    const wrapper = mount(InfoTip, { props: { label: 'X', text: 'Y' }, attachTo: document.body })
    const button = wrapper.find('button')
    button.element.focus()
    expect(document.activeElement).toBe(button.element)
    await button.trigger('keydown', { key: 'Escape' })
    expect(document.activeElement).not.toBe(button.element)
    wrapper.unmount()
  })
})
