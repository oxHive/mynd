import { describe, it, expect } from 'vitest'
import { DAY, growthSummary, periodReadout } from './analytics.js'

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
