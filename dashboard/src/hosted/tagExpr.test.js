import { describe, expect, it } from 'vitest'
import { matchesTagExpr } from './tagExpr.js'

// Same rules as src/tag_query.rs.
describe('matchesTagExpr', () => {
  const tags = ['project:shop', 'topic:billing']

  it.each([
    ['tag:project:shop', true],
    ['tag:PROJECT:shop', true],
    ['tag:project:shop & tag:topic:billing', true],
    ['tag:project:shop & tag:x', false],
    ['!tag:topic:search', true],
    ['!!tag:topic:billing', true],
    ['(tag:x | tag:topic:billing) & tag:project:shop', true],
    ['tag:topic:billing | tag:x & tag:y', true], // & binds tighter than |
  ])('%s is %s', (expr, expected) => {
    expect(matchesTagExpr(expr, tags)).toBe(expected)
  })

  it.each(['tag:', '(tag:x', 'tag:x tag:y', 'tag:x &', 'shop', ''])('refuses %j', expr => {
    expect(() => matchesTagExpr(expr, tags)).toThrow()
  })
})
