import { describe, it, expect } from 'vitest'
import { nextInDirection, startNode, announceNode } from './graphNav.js'

const pts = [
  { id: 'A', x: 0, y: 0 }, { id: 'B', x: 100, y: 0 }, { id: 'C', x: 0, y: 100 },
  { id: 'D', x: 100, y: 10 }, { id: 'E', x: -50, y: -200 },
]

describe('nextInDirection', () => {
  it('picks the lowest along + 2 × sideways score', () => {
    expect(nextInDirection(pts, 'A', 'ArrowRight')).toBe('B')   // B 100, D 120
    expect(nextInDirection(pts, 'A', 'ArrowDown')).toBe('C')    // C 100, D 210
    expect(nextInDirection(pts, 'A', 'ArrowLeft')).toBe('E')    // only E is ahead
    expect(nextInDirection(pts, 'A', 'ArrowUp')).toBe('E')      // y-down: up is negative y
  })
  it('prefers straight ahead over a closer diagonal', () => {
    const p = [{ id: 'A', x: 0, y: 0 }, { id: 'P', x: 100, y: 0 }, { id: 'Q', x: 50, y: 40 }]
    expect(nextInDirection(p, 'A', 'ArrowRight')).toBe('P')     // Q scores 130
  })
  it('ignores nodes level with or behind the cursor', () => {
    expect(nextInDirection(pts, 'B', 'ArrowRight')).toBe(null)  // D has along 0
  })
  it('returns null for an unknown start or an empty list', () => {
    expect(nextInDirection(pts, 'Z', 'ArrowRight')).toBe(null)
    expect(nextInDirection([], 'A', 'ArrowRight')).toBe(null)
  })
})

describe('startNode', () => {
  it('starts on the preferred node when it is in the list', () => {
    expect(startNode(pts, 'C', { x: 100, y: 0 })).toBe('C')
  })
  it('falls back to the node nearest the center', () => {
    expect(startNode(pts, 'gone', { x: 90, y: 5 })).toBe('B')
    expect(startNode(pts, null, { x: 90, y: 5 })).toBe('B')
  })
  it('returns null when nothing is visible', () => {
    expect(startNode([], 'A', { x: 0, y: 0 })).toBe(null)
  })
})

describe('announceNode', () => {
  it('matches the design wording', () => {
    expect(announceNode({ title: 'Kafka consumer setup', layer: 'personal', connections: 3, cluster: 'kafka' }))
      .toBe('Kafka consumer setup. personal memory, 3 connections, cluster kafka.')
  })
  it('uses the singular and drops a missing cluster', () => {
    expect(announceNode({ title: 'Solo', layer: 'workspace', connections: 1, cluster: null }))
      .toBe('Solo. workspace memory, 1 connection.')
  })
})
