// @vitest-environment node
// MYND-003: theme tokens must meet WCAG contrast in both themes. Reads
// style.css directly (a ?raw import may be stubbed by Vitest's CSS handling).
import { describe, it, expect } from 'vitest'
import { readFileSync } from 'node:fs'
import { parse } from 'vue/compiler-sfc'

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
// --chip fills hovers, segmented controls and code snippets; the one field on it is guarded below.
const INPUT_SURFACES = TEXT_SURFACES.filter(s => s !== 'chip')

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
    expect(dark).toMatchObject({ 'fg-faint': '#838e93', 'field-line': '#5f6e74' })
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
    it(`${name}: --field-line is at least 3:1 on every surface an input sits on`, () => {
      expect(INPUT_SURFACES.filter(s => contrast(t['field-line'], t[s]) < 3)).toEqual([])
    })
  }
})

// The resting --field-line is close to --accent (1.51:1 light, 1.98:1 dark), so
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

// Fields (input, textarea, select, or a field-bordered element) that draw a border on a --chip
// fill: a static bg-chip class token, or a style using --chip or its aliases, on the element or
// an ancestor. "tag:line" each.
// shortcut: reads static class and style only; misses :class/:style bindings, class strings in
// JS, scoped <style> rules and fields inside child components. Parse those if a field lands there.
const ELEMENT = 1, ATTRIBUTE = 6 // vue/compiler-sfc doesn't export NodeTypes
// --chip and every token style.css sets to var(--chip) (--hm-bg-elevated, --hm-mono-bg).
const CHIP_NAMES = ['chip', ...[...css.matchAll(/--([\w-]+)\s*:\s*var\(--chip\)/g)].map(m => m[1])]
const CHIP_FILL = new RegExp(`var\\(--(${CHIP_NAMES.join('|')})\\)`)
const staticAttr = (el, name) => el.props.find(p => p.type === ATTRIBUTE && p.name === name)?.value?.content ?? ''
function fieldsOnChip(source) {
  const out = []
  const walk = (node, onChip) => {
    for (const el of node.children ?? []) {
      if (el.type !== ELEMENT) continue
      const cls = staticAttr(el, 'class').split(/\s+/)
      const style = staticAttr(el, 'style')
      const chip = onChip || cls.includes('bg-chip') || CHIP_FILL.test(style)
      const field = (['input', 'textarea', 'select'].includes(el.tag) || cls.includes('hm-input') || cls.includes('border-field-line')) &&
        !/border:\s*(none|0)\b/.test(style)
      if (chip && field) out.push(`${el.tag}:${el.loc.start.line}`)
      walk(el, chip)
    }
  }
  const ast = parse(source).descriptor.template?.ast
  if (ast) walk(ast, false)
  return out
}

describe('no input on a --chip fill', () => {
  it('finds fields on a chip fill, not on a hover-only one', () => {
    expect(fieldsOnChip('<template><div class="rounded bg-chip"><span><input class="hm-input"></span></div></template>')).toEqual(['input:1'])
    expect(fieldsOnChip('<template><div style="background: var(--chip)"><textarea /></div></template>')).toEqual(['textarea:1'])
    expect(fieldsOnChip('<template><div class="hover:bg-chip"><input></div><div class="bg-chip"><button>x</button></div></template>')).toEqual([])
  })
  it('sees the --chip aliases and skips fields that draw no border', () => {
    expect(fieldsOnChip('<template><div style="background:var(--hm-bg-elevated)"><input class="hm-input"></div></template>')).toEqual(['input:1'])
    expect(fieldsOnChip('<template><textarea class="hm-input" style="background:var(--hm-mono-bg)"></textarea></template>')).toEqual(['textarea:1'])
    expect(fieldsOnChip('<template><div class="bg-chip"><input class="hm-input" style="height:16px; border:none"></div></template>')).toEqual([])
  })
  // The raw-content editor's own fill is the mono background (--chip): its border is 2.92:1
  // against that fill but 3.59:1 against the page around it, so the field stays visible.
  it('no template puts a field on a chip fill (its border is under 3:1 there), except the raw editor', () => {
    expect(Object.entries(templates).flatMap(([f, s]) => fieldsOnChip(s).map(x => `${f} ${x.replace(/:\d+$/, '')}`)))
      .toEqual(['/src/components/memories/MemoryDetail.vue textarea'])
  })
})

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
