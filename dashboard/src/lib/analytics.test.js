import { describe, it, expect } from 'vitest'
import { DAY, buildBuckets, growthSummary, periodReadout } from './analytics.js'

// Local noon: labels use the local time zone.
const at = (month, day) => new Date(2026, month - 1, day, 12).getTime() / 1000
// Buckets from [month, day, count], starting with `before` memories.
function buckets(before, step, rows) {
  let cum = before
  return rows.map(([m, d, count]) => ({ s: at(m, d), e: at(m, d) + step * DAY, count, cum: (cum += count) }))
}
const WEEKS = [[10, 27, 8], [11, 3, 9], [11, 10, 7], [11, 17, 8], [11, 24, 6]]

describe('growth chart texts (MYND-012)', () => {
  it.each([
    ['a range', buckets(174, 7, WEEKS), 7, 'the last 90 days',
      '212 memories stored. 38 added in the last 90 days (up 22%). Busiest: week of Nov 3, with 9 added.'],
    ['All: no added part', buckets(0, 30, [[10, 4, 5], [11, 3, 9]]), 30, undefined,
      '14 memories stored. Busiest: Nov, with 9 added.'],
    ['empty at range start: no percentage', buckets(0, 1, [[11, 3, 2], [11, 4, 1]]), 1, 'the last 30 days',
      '3 memories stored. 3 added in the last 30 days. Busiest: Nov 3, with 2 added.'],
    ['nothing added: no busiest', buckets(5, 1, [[11, 3, 0]]), 1, 'the last 30 days',
      '5 memories stored. 0 added in the last 30 days (up 0%).'],
    ['one memory', buckets(0, 1, [[11, 3, 1]]), 1, undefined,
      '1 memory stored. Busiest: Nov 3, with 1 added.'],
  ])('growthSummary: %s', (_, b, step, label, text) => {
    expect(growthSummary(b, step, label)).toBe(text)
  })

  it('periodReadout names the period by its step', () => {
    const b = { s: at(11, 3), e: at(11, 10), count: 9, cum: 212 }
    expect(periodReadout(b, 7)).toBe('Week of Nov 3: 9 added, 212 total.')
    expect(periodReadout(b, 1)).toBe('Nov 3: 9 added, 212 total.')
    expect(periodReadout(b, 30)).toBe('Nov: 9 added, 212 total.')
  })
})

describe('buildBuckets follows the local calendar (MYND-012)', () => {
  const ts = (...a) => new Date(...a).getTime() / 1000
  const now = ts(2026, 11, 22, 15) // Dec 22, 15:00
  const created = (...times) => times.map(created_at => ({ created_at }))
  const RANGES = [30, 90, null]

  it('counts a memory created this morning under today', () => {
    const { buckets, step } = buildBuckets(created(ts(2026, 11, 22, 9), ts(2026, 11, 21, 23)), 30, now)
    expect(buckets.slice(-2).map(b => periodReadout(b, step))).toEqual(['Dec 21: 1 added, 1 total.', 'Dec 22: 1 added, 2 total.'])
  })

  it('starts every period at a local midnight, without gaps, and ends with today', () => {
    for (let age = 0; age <= 800; age += 1) for (const range of RANGES) {
      const { buckets } = buildBuckets(created(now - age * DAY), range, now)
      buckets.forEach((b, i) => {
        expect(new Date(b.s * 1000).getHours()).toBe(0)
        if (i) expect(b.s).toBe(buckets[i - 1].e)
      })
      expect(buckets.at(-1).s).toBeLessThanOrEqual(now)
      expect(buckets.at(-1).e).toBeGreaterThan(now)
      expect(buckets.at(-1).cum).toBe(1)
    }
  })

  it('uses calendar months for a long history', () => {
    const { buckets, step } = buildBuckets(created(ts(2026, 0, 28, 12), ts(2026, 11, 19, 12)), null, now)
    expect(step).toBe(30)
    expect(buckets).toHaveLength(12)
    expect(growthSummary(buckets, step)).toBe('2 memories stored. Busiest: Jan, with 1 added.')
    expect(periodReadout(buckets.at(-1), step)).toBe('Dec: 1 added, 2 total.')
  })

  // The "Added last 90 days" card counts exactly 90 x 24h.
  it('adds up to the same window as the stat card', () => {
    const edge = now - 90 * DAY
    const { buckets } = buildBuckets(created(edge - 60, edge + 60, now), 90, now)
    expect(buckets).toHaveLength(13)
    expect(buckets.reduce((n, b) => n + b.count, 0)).toBe(2)
    expect(buckets.at(-1).cum).toBe(3)
  })

  it.each(RANGES)('counts memories from a clock that runs ahead under today (range %s)', range => {
    const { buckets } = buildBuckets(created(now + DAY, now + 3 * DAY), range, now)
    expect(buckets.at(-1)).toMatchObject({ count: 2, cum: 2 })
  })
})
