// @vitest-environment node
// MYND-003: theme tokens must meet WCAG contrast in both themes. Reads
// style.css directly (a ?raw import may be stubbed by Vitest's CSS handling).
import { describe, it, expect } from 'vitest'
import { readFileSync } from 'node:fs'

// Hex tokens per theme, names without "--". Dark starts from light, as in the
// browser, since :root[data-theme="dark"] only overrides.
function themeTokens(source) {
  const own = { ':root': {}, ':root[data-theme="dark"]': {} }
  const text = source.replace(/\/\*[\s\S]*?\*\//g, '')
  for (const [, selectors, body] of text.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    for (const sel of selectors.split(',').map(s => s.trim())) {
      if (!own[sel]) continue
      for (const [, name, hex] of body.matchAll(/--([\w-]+)\s*:\s*(#[0-9a-f]{6})\s*;/gi)) own[sel][name] = hex.toLowerCase()
    }
  }
  const light = own[':root']
  return { light, dark: { ...light, ...own[':root[data-theme="dark"]'] } }
}

// WCAG 2.x contrast ratio of two #rrggbb colors.
function contrast(a, b) {
  const lum = hex => {
    const [r, g, bl] = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16) / 255)
      .map(c => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4))
    return 0.2126 * r + 0.7152 * g + 0.0722 * bl
  }
  const [hi, lo] = [lum(a), lum(b)].sort((x, y) => y - x)
  return (hi + 0.05) / (lo + 0.05)
}

const css = readFileSync(new URL('./style.css', import.meta.url), 'utf8')
const { light, dark } = themeTokens(css)
const themes = { light, dark }
const TEXT_SURFACES = ['bg', 'panel', 'card', 'card-hover', 'chip', 'field']

describe('theme tokens (MYND-003)', () => {
  it('reads both themes from style.css', () => {
    expect(light.card).toBe('#ffffff')
    expect(dark.card).toBe('#151d20')
  })
  it('falls back to light for tokens the dark block omits, and ignores comments and non-hex values', () => {
    const t = themeTokens(':root { --a: #111111; --b: #222222; --c: rgba(0,0,0,.4); /* --d: #444444; */ } :root[data-theme="dark"] { --a: #333333; }')
    expect(t.light).toEqual({ a: '#111111', b: '#222222' })
    expect(t.dark).toEqual({ a: '#333333', b: '#222222' })
  })
  it('uses the MYND-003 values', () => {
    expect(light).toMatchObject({ 'fg-faint': '#5f6a70', workspace: '#44704f', ok: '#44704f', 'field-line': '#717c82' })
    expect(dark).toMatchObject({ 'fg-faint': '#838e93', 'field-line': '#56646a' })
  })
  it('computes WCAG ratios', () => {
    expect(contrast('#000000', '#ffffff')).toBeCloseTo(21, 5)
    expect(contrast('#ffffff', '#ffffff')).toBeCloseTo(1, 5)
    expect(contrast('#5f6a70', '#f0f4f7')).toBeCloseTo(5.02, 2)
  })
  for (const [name, t] of Object.entries(themes)) {
    it(`${name}: --fg-faint is at least 4.5:1 on every text surface`, () => {
      expect(TEXT_SURFACES.filter(s => contrast(t['fg-faint'], t[s]) < 4.5)).toEqual([])
    })
    it(`${name}: --workspace text is at least 4.5:1 on --workspace-soft and --card`, () => {
      expect(['workspace-soft', 'card'].filter(s => contrast(t.workspace, t[s]) < 4.5)).toEqual([])
    })
    it(`${name}: --ok equals --workspace`, () => {
      expect(t.ok).toBe(t.workspace)
    })
    it(`${name}: --field-line is at least 3:1 on --field`, () => {
      expect(contrast(t['field-line'], t.field)).toBeGreaterThanOrEqual(3)
    })
  }
})
