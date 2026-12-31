import { describe, it, expect } from 'vitest'
import { mount } from '@vue/test-utils'
import FilterChip from './FilterChip.vue'

describe('FilterChip', () => {
  const classes = props => mount(FilterChip, { props: { label: 'x', ...props } }).classes()

  // The space layer keeps the design system's token name, --workspace.
  it.each([['personal', 'personal'], ['space', 'workspace'], ['org', 'org']])('an active %s chip is a solid layer fill with --on-fill text', (layer, token) => {
    expect(classes({ active: true, layer })).toEqual(expect.arrayContaining([`bg-${token}`, `border-${token}`, 'text-on-fill']))
  })

  it('an active chip without a layer is --fg-strong with white text, and --accent with --accent-fg in dark', () => {
    expect(classes({ active: true })).toEqual(expect.arrayContaining(
      ['bg-fg-strong', 'border-fg-strong', 'text-white', 'dark:bg-accent', 'dark:border-accent', 'dark:text-accent-fg']))
  })

  it('an inactive chip is outlined on --panel, whatever its layer', () => {
    const c = classes({ active: false, layer: 'org' })
    expect(c).toEqual(expect.arrayContaining(['border-line-strong', 'bg-panel', 'text-fg-muted', 'hover:border-fg-faint', 'hover:text-fg']))
    expect(c.filter(k => k.includes('org'))).toEqual([])
  })

  it('sets no inline colors', () => {
    expect(mount(FilterChip, { props: { label: 'x', active: true, layer: 'org' } }).attributes('style')).toBeUndefined()
  })

  it('reports its state with aria-pressed', () => {
    const on = mount(FilterChip, { props: { label: 'list', active: true } })
    const off = mount(FilterChip, { props: { label: 'list', active: false } })
    expect(on.attributes('aria-pressed')).toBe('true')
    expect(off.attributes('aria-pressed')).toBe('false')
  })
})
