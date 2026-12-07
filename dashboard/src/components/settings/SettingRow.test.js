import { describe, it, expect } from 'vitest'
import { mount } from '@vue/test-utils'
import SettingRow from './SettingRow.vue'

describe('SettingRow', () => {
  it('shows an InfoTip when info is set', () => {
    const withInfo = mount(SettingRow, { props: { label: 'X', info: 'Y' } })
    expect(withInfo.find('button[aria-label="About X"]').exists()).toBe(true)
    expect(withInfo.find('[role="tooltip"]').text()).toBe('Y')

    const without = mount(SettingRow, { props: { label: 'X' } })
    expect(without.find('button').exists()).toBe(false)
  })
})
