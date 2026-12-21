import { describe, it, expect, beforeEach } from 'vitest'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import Legend from './Legend.vue'
import { useUiStore } from '../../stores/ui.js'

describe('Legend', () => {
  beforeEach(() => setActivePinia(createPinia()))

  it('lists org after workspace when the org layer is configured (MYND-014)', () => {
    useUiStore().orgInfo = { configured: true }
    const items = mount(Legend).findAll('span.flex').map(s => s.text())
    expect(items.indexOf('org')).toBe(items.indexOf('workspace') + 1)
  })

  it('leaves org out otherwise', () => {
    expect(mount(Legend).text()).not.toMatch(/\borg\b/)
  })
})
