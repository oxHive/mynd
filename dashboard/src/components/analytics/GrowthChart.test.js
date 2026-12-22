import { describe, it, expect } from 'vitest'
import { mount } from '@vue/test-utils'
import GrowthChart from './GrowthChart.vue'
import { DAY } from '../../lib/analytics.js'

// jsdom has no ResizeObserver.
globalThis.ResizeObserver ??= class { observe() {} disconnect() {} }

// Weekly buckets on Nov 3, 10 and 17 (local noon: labels use the local time zone).
const week = (day, count, cum) => {
  const s = new Date(2026, 10, day, 12).getTime() / 1000
  return { s, e: s + 7 * DAY, count, cum }
}
const BUCKETS = [week(3, 9, 9), week(10, 2, 11), week(17, 1, 12)]
const open = (props = {}) => mount(GrowthChart, { props: { buckets: BUCKETS, step: 7, rangeLabel: 'the last 90 days', ...props }, attachTo: document.body })

describe('GrowthChart (MYND-012)', () => {
  it('shows the summary above the chart', () => {
    const w = open()
    expect(w.get('p.growth-summary').text()).toBe('12 memories stored. 12 added in the last 90 days. Busiest: week of Nov 3, with 9 added.')
    expect(w.html().indexOf('growth-summary')).toBeLessThan(w.html().indexOf('<svg'))
  })
})
