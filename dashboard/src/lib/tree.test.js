import { describe, it, expect } from 'vitest'
import { buildOutline, countMatches, pathTo } from './tree.js'

const node = (id, pointers = [], extra = {}) => ({
  id, title: id.toUpperCase(), role: null, tokens: 1, homes: [], updated_at: 0, reachable: true,
  pointers: pointers.map(target_id => ({ target_id, text: `to ${target_id}` })),
  ...extra,
})
const under = (outline, id) => outline.children.get(id)?.map(n => n.id)

describe('buildOutline', () => {
  it('places each memory once under the first index that points to it, even with a cycle', () => {
    const outline = buildOutline({
      root_id: 'r',
      nodes: [
        node('r', ['a', 'b'], { homes: ['a'] }),
        node('a', ['c', 'r'], { homes: ['r'] }),
        node('b', ['c'], { homes: ['r'] }),
        node('c', [], { homes: ['a', 'b'] }),
      ],
    })
    expect(outline.root.id).toBe('r')
    expect(under(outline, 'r')).toEqual(['a', 'b'])
    expect(under(outline, 'a')).toEqual(['c'])
    expect(outline.children.has('b')).toBe(false)
    expect([...outline.parents]).toEqual([['a', 'r'], ['b', 'r'], ['c', 'a']])
    expect(outline.unfiled).toEqual([]) // filed twice is still filed
  })

  it('lists unreached memories as unfiled and copes without a root', () => {
    const outline = buildOutline({ root_id: null, nodes: [node('x', [], { reachable: false })] })
    expect(outline.root).toBeNull()
    expect(outline.children.size).toBe(0)
    expect(outline.unfiled.map(n => n.id)).toEqual(['x'])
  })

  it('copes with two indexes that point at each other', () => {
    const reached = buildOutline({ root_id: 'r', nodes: [node('r', ['a']), node('a', ['b']), node('b', ['a'])] })
    expect(under(reached, 'a')).toEqual(['b'])
    expect(reached.children.has('b')).toBe(false)
    expect(pathTo(reached, 'b').map(i => i.id)).toEqual(['a'])

    const cutOff = buildOutline({
      root_id: 'r',
      nodes: [node('r'), node('a', ['b'], { reachable: false }), node('b', ['a'], { reachable: false })],
    })
    expect(cutOff.unfiled.map(n => n.id)).toEqual(['a', 'b'])
    expect(countMatches(cutOff, new Set(['a', 'b'])).get('a')).toBe(1)
  })

  it('copes with an index that points at itself or at a deleted memory', () => {
    const outline = buildOutline({ root_id: 'r', nodes: [node('r', ['r', 'a']), node('a', ['a', 'gone'])] })
    expect(under(outline, 'r')).toEqual(['a'])
    expect(outline.children.has('a')).toBe(false)
    expect(countMatches(outline, new Set(['r', 'a'])).get('r')).toBe(2)
  })
})

describe('pathTo', () => {
  const outline = buildOutline({
    root_id: 'r',
    nodes: [node('r', ['a']), node('a', ['b']), node('b', ['c']), node('c'), node('x', [], { reachable: false })],
  })

  it('gives the path to a deep memory', () => {
    expect(pathTo(outline, 'c')).toEqual([{ id: 'a', title: 'A' }, { id: 'b', title: 'B' }])
  })

  it('is empty for the root, an unfiled memory and an unknown one', () => {
    for (const id of ['r', 'a', 'x', 'nope']) expect(pathTo(outline, id), id).toEqual([])
  })
})

it('counts the matches at and under each memory, a memory with two homes once', () => {
  const outline = buildOutline({
    root_id: 'r',
    nodes: [node('r', ['a', 'b']), node('a', ['c']), node('b', ['c', 'd']), node('c'), node('d'), node('x', [], { reachable: false })],
  })
  expect(Object.fromEntries(countMatches(outline, new Set(['b', 'c', 'x'])))).toEqual({ r: 2, a: 1, b: 1, c: 1, d: 0, x: 1 })
})
