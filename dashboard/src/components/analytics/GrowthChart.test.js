import { describe, it, expect, afterEach } from 'vitest'
import { mount, enableAutoUnmount } from '@vue/test-utils'
import GrowthChart from './GrowthChart.vue'
import { DAY } from '../../lib/analytics.js'

// jsdom has no ResizeObserver.
globalThis.ResizeObserver ??= class { observe() {} disconnect() {} }
enableAutoUnmount(afterEach)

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
  const plot = w => w.get('.growth-plot')
  const live = w => w.get('[aria-live="polite"]').text()
  // Returns the event, to check defaultPrevented.
  async function press(w, key, opts = {}) {
    const e = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...opts })
    plot(w).element.dispatchEvent(e)
    await w.vm.$nextTick()
    return e
  }

  it('the plot is a named, described group and the SVG is hidden', () => {
    const w = open()
    const a = plot(w).attributes()
    expect(a).toMatchObject({ tabindex: '0', role: 'group' })
    expect(document.getElementById(a['aria-labelledby']).className).toBe('growth-summary')
    expect(document.getElementById(a['aria-describedby']).textContent).toBe('Use the left and right arrow keys to read each period.')
    expect(w.get('svg').attributes('aria-hidden')).toBe('true')
  })

  it('focus reads the latest period, and the keys move from there', async () => {
    const w = open()
    await plot(w).trigger('focus')
    expect(live(w)).toBe('Week of Nov 17: 1 added, 12 total.')
    for (const [key, day] of [['ArrowLeft', 10], ['Home', 3], ['ArrowLeft', 3], ['ArrowRight', 10], ['End', 17], ['ArrowRight', 17]]) {
      await press(w, key)
      expect(live(w)).toContain(`Week of Nov ${day}:`)
      expect(w.get('.growth-tip').text()).toContain(`Nov ${day} →`)
    }
  })

  it.each(['Escape', 'blur'])('%s clears the readout', async how => {
    const w = open()
    await plot(w).trigger('focus')
    if (how === 'blur') await plot(w).trigger('blur')
    else await press(w, how)
    expect(live(w)).toBe('')
    expect(w.find('.growth-tip').exists()).toBe(false)
  })

  it('takes only its own keys', async () => {
    const w = open()
    await plot(w).trigger('focus')
    for (const key of ['Home', 'ArrowRight', 'ArrowLeft', 'End']) expect((await press(w, key)).defaultPrevented).toBe(true)
    const others = [['Tab'], [' '], ['ArrowLeft', { altKey: true }], ['ArrowLeft', { ctrlKey: true }], ['ArrowLeft', { metaKey: true }]]
    for (const [key, opts] of others) {
      expect((await press(w, key, opts)).defaultPrevented).toBe(false)
      expect(live(w)).toContain('Nov 17')
    }
  })

  it('survives a shorter list', async () => {
    const w = open()
    await plot(w).trigger('focus')
    await w.setProps({ buckets: BUCKETS.slice(0, 1) })
    expect(live(w)).toBe('')
    expect(w.find('.growth-tip').exists()).toBe(false)
    await press(w, 'ArrowLeft')
    expect(live(w)).toBe('Week of Nov 3: 9 added, 9 total.')
  })

  it('after the mouse leaves, an arrow key starts from the latest period', async () => {
    const w = open()
    await plot(w).trigger('focus')
    await press(w, 'Home')
    await w.get('svg').trigger('mouseleave')
    expect(live(w)).toBe('')
    await press(w, 'ArrowLeft')
    expect(live(w)).toContain('Nov 10')
  })
  // Base font size is a zoom on <html>: the pointer is in zoomed px, the chart is not.
  it('the mouse selects the period under it at a 20px base font', async () => {
    const w = open()
    const zoom = 20 / 14
    w.get('svg').element.getBoundingClientRect = () => ({ left: 0, width: 320 * zoom })
    await w.get('svg').trigger('mousemove', { clientX: 156 * zoom }) // center of the middle column
    expect(live(w)).toContain('Nov 10')
  })
})
