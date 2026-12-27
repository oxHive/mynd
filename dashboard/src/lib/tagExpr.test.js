import { describe, expect, it } from 'vitest'
import { looksLikeTagExpr, matchesTagExpr, parseTagExpr } from './tagExpr.js'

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

describe('parseTagExpr', () => {
  it('parses once and is reused for many memories', () => {
    const match = parseTagExpr('!(tag:a & !(tag:b | !tag:c))')
    expect(match(['b'])).toBe(true)
    expect(match(['a', 'c'])).toBe(false)
    expect(match(['a', 'b', 'c'])).toBe(true)
  })

  it('reports a bad expression even when there is nothing to match', () => {
    for (const bad of ['tag:a &', 'tag:a)', '(tag:a', 'tag:a & oops', 'tag:']) expect(() => parseTagExpr(bad)).toThrow()
  })

  it('has the limits of src/tag_query.rs: 1024 bytes, 32 levels', () => {
    expect(() => parseTagExpr('tag:' + 'a'.repeat(1024))).toThrow(/1024/)
    expect(() => parseTagExpr('('.repeat(33) + 'tag:a' + ')'.repeat(33))).toThrow(/32/)
    expect(parseTagExpr('('.repeat(32) + 'tag:a' + ')'.repeat(32))(['a'])).toBe(true)
    expect(() => parseTagExpr('!'.repeat(1000) + 'tag:a')).toThrow(/32/)
  })
})

describe('looksLikeTagExpr', () => {
  it.each([['tag:x', true], ['  tag:x', true], ['!tag:x', true], ['(tag:x', true], ['my title', false]])(
    'looksLikeTagExpr(%j) is %s', (q, yes) => expect(looksLikeTagExpr(q)).toBe(yes))
})
