// @vitest-environment node
// MYND-003: theme tokens must meet WCAG contrast in both themes. Reads
// style.css directly (a ?raw import may be stubbed by Vitest's CSS handling).
import { describe, it, expect } from 'vitest'
import { readFileSync } from 'node:fs'

// Hex tokens per theme, names without "--". Dark starts from light, as in the
// browser, since :root[data-theme="dark"] only overrides. `odd` lists tokens
// declared with any other value, so a check never silently reads a fallback.
function themeTokens(source) {
  const own = { ':root': {}, ':root[data-theme="dark"]': {} }
  const odd = new Set()
  const text = source.replace(/\/\*[\s\S]*?\*\//g, '')
  for (const [, selectors, body] of text.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    for (const sel of selectors.split(',').map(s => s.trim())) {
      if (!own[sel]) continue
      for (const [, name, raw] of body.matchAll(/--([\w-]+)\s*:\s*([^;]+)(?:;|$)/g)) {
        const v = raw.trim().toLowerCase()
        if (/^#[0-9a-f]{6}$/.test(v)) own[sel][name] = v
        else odd.add(name)
      }
    }
  }
  const light = own[':root']
  return { light, dark: { ...light, ...own[':root[data-theme="dark"]'] }, odd: [...odd] }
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
const { light, dark, odd } = themeTokens(css)
const themes = { light, dark }
const TEXT_SURFACES = ['bg', 'panel', 'card', 'card-hover', 'chip', 'field']

describe('theme tokens (MYND-003)', () => {
  it('reads both themes from style.css', () => {
    expect(light.card).toBe('#ffffff')
    expect(dark.card).toBe('#151d20')
  })
  it('declares every checked token as #rrggbb', () => {
    expect([...TEXT_SURFACES, 'fg-faint', 'workspace', 'workspace-soft', 'ok', 'field-line'].filter(n => odd.includes(n))).toEqual([])
  })
  it('falls back to light for tokens the dark block omits, and ignores comments and non-hex values', () => {
    const t = themeTokens(':root { --a: #111111; --b: #222222; --c: rgba(0,0,0,.4); /* --d: #444444; */ } :root[data-theme="dark"] { --a: #333333; }')
    expect(t.light).toEqual({ a: '#111111', b: '#222222' })
    expect(t.dark).toEqual({ a: '#333333', b: '#222222' })
    expect(t.odd).toEqual(['c'])
    expect(themeTokens(':root[data-theme="dark"] { --a: #333 } :root { --b: #444444 }').odd).toEqual(['a'])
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

// The resting --field-line is close to --accent (1.51:1 light, 2.29:1 dark), so
// a focus cue that only recolors the border is too faint. A solid 1px accent
// ring outside the border marks focus on the surface around the input.
const FOCUS_RING = '0 0 0 1px var(--accent), 0 0 0 4px var(--accent-ring)'

function ruleBody(source, selector) {
  const text = source.replace(/\/\*[\s\S]*?\*\//g, '')
  for (const [, selectors, body] of text.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    if (selectors.split(',').map(s => s.trim()).includes(selector)) return body
  }
}

const templates = import.meta.glob('/src/**/*.vue', { query: '?raw', import: 'default', eager: true })

describe('input focus ring', () => {
  it('.hm-input:focus draws a solid 1px accent ring inside the glow', () => {
    expect(ruleBody(css, '.hm-input:focus')).toMatch(/box-shadow:\s*0 0 0 1px var\(--accent\), 0 0 0 4px var\(--accent-ring\);/)
  })
  // Input fields only: an element's own focus/focus-within glow. A peer-focus
  // glow (Switch) sits on a track that turns accent when on, so it needs a
  // different cue.
  it('every input focus glow in a template includes the solid ring', () => {
    const glows = Object.entries(templates).flatMap(([f, s]) =>
      [...s.matchAll(/(?<![\w-])focus(?:-within)?:shadow-\[([^\]]*--accent-ring[^\]]*)\]/g)].map(m => `${f}: ${m[1]}`))
    expect(glows.length).toBeGreaterThan(0)
    expect(glows.filter(g => !g.endsWith(': ' + FOCUS_RING.replaceAll(', ', ',').replaceAll(' ', '_')))).toEqual([])
  })
  for (const [name, t] of Object.entries(themes)) {
    it(`${name}: the accent ring is at least 3:1 on every surface an input sits on`, () => {
      expect(TEXT_SURFACES.filter(s => contrast(t.accent, t[s]) < 3)).toEqual([])
    })
  }
})

describe('text on colored fills (MYND-004)', () => {
  it('declares every checked token as #rrggbb', () => {
    expect(['on-fill', 'danger', 'personal', 'personal-soft'].filter(n => odd.includes(n))).toEqual([])
  })
  it('uses the MYND-004 values', () => {
    expect(light['on-fill']).toBe('#ffffff')
    expect(dark['on-fill']).toBe('#0b0f10')
  })
  it('maps --on-fill in the Tailwind @theme block', () => {
    // Up to the first nested block (@keyframes), which comes after the color mappings.
    const theme = css.replace(/\/\*[\s\S]*?\*\//g, '').match(/@theme\s*\{([^}]*)/)[1]
    expect(theme).toMatch(/--color-on-fill:\s*var\(--on-fill\);/)
  })
  it('.hm-btn-danger text is --on-fill', () => {
    expect(ruleBody(css, '.hm-btn-danger')).toMatch(/color:\s*var\(--on-fill\);/)
  })
  for (const [name, t] of Object.entries(themes)) {
    it(`${name}: --on-fill is at least 4.5:1 on --danger`, () => {
      expect(contrast(t['on-fill'], t.danger)).toBeGreaterThanOrEqual(4.5)
    })
    // Active layer chips are a soft fill with colored text, not a solid fill.
    it(`${name}: active personal and workspace chip text is at least 4.5:1 on its soft fill`, () => {
      expect(['personal', 'workspace'].filter(l => contrast(t[l], t[`${l}-soft`]) < 4.5)).toEqual([])
    })
  }
})

// #154: --fg-faint is below 4.5:1 on tinted fills (4.31:1 on --personal-soft in
// both themes), so faint text stays on TEXT_SURFACES. --fg-muted is the floor on tints.
const SOFT_SURFACES = ['personal-soft', 'workspace-soft', 'org-soft', 'gold-soft', 'danger-soft']
// Follows var() aliases (hm-bg-elevated -> chip); a token with a value is itself.
const surfaceOf = name => {
  const alias = css.match(new RegExp(`--${name}:\\s*var\\(--([\\w-]+)\\)`))?.[1]
  return alias ? surfaceOf(alias) : name
}
const memoryCard = templates['/src/components/memories/MemoryCard.vue']
// The <style> block alone: on the whole file the first rule's selector swallows the template.
const cardStyle = memoryCard.split(/<style[^>]*>/)[1]

describe('text on tinted backgrounds (#154)', () => {
  it('declares every checked token as #rrggbb', () => {
    expect([...SOFT_SURFACES, 'fg-muted'].filter(n => odd.includes(n))).toEqual([])
  })
  // The card carries the faint date, so each of its states sits on a text surface.
  it('every MemoryCard background is a surface faint text passes on', () => {
    const bgs = [...memoryCard.matchAll(/background(?:-color)?:\s*var\(--([\w-]+)/g)].map(m => surfaceOf(m[1]))
    expect(bgs.length).toBeGreaterThan(0)
    expect(bgs.filter(s => !TEXT_SURFACES.includes(s))).toEqual([])
  })
  // A border, not an inset shadow: forced-colors mode drops box-shadows.
  it('a selected MemoryCard shows its layer as a 3px left border with the small shadow, as in the design', () => {
    expect(ruleBody(cardStyle, '.memory-card')).toMatch(/border-left:\s*3px solid transparent;/)
    expect(['personal', 'workspace', 'org'].filter(l => {
      const body = ruleBody(cardStyle, `.memory-card--selected-${l}`) ?? ''
      return !body.includes(`border-left-color: var(--hm-${l});`) || !/box-shadow:\s*var\(--shadow-sm\);/.test(body)
    })).toEqual([])
  })
  // The handoff keeps the edge on hover (hover:border-l-personal): hover recolors the other sides only.
  it('hovering or focusing a MemoryCard keeps its left edge', () => {
    expect(ruleBody(cardStyle, '.memory-card:hover')).not.toMatch(/border(-left)?(-color)?:/)
  })
  for (const [name, t] of Object.entries(themes)) {
    it(`${name}: --fg-muted is at least 4.5:1 on every soft surface`, () => {
      expect(SOFT_SURFACES.filter(s => contrast(t['fg-muted'], t[s]) < 4.5)).toEqual([])
    })
  }
})
